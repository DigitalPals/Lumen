//! Google News RSS feeds: keyless, trend-ranked headline sections plus
//! search feeds for free-form queries.

use chrono::{DateTime, Utc};
use quick_xml::{Reader, events::Event};

use crate::{
    error::{Error, Result},
    types::{NewsItem, Topic},
};

const PROVIDER: &str = "Google News";
const BASE_URL: &str = "https://news.google.com/rss";

/// Fetches the trend-ranked headline feed for a topic.
///
/// `language` is a BCP 47 tag such as `en-US` or `nl`; `country` is an
/// ISO 3166-1 alpha-2 code such as `US` or `NL`.
///
/// # Errors
///
/// Returns an error when the request fails, the feed answers with a
/// non-success status, or the response is not parseable RSS.
pub async fn fetch_topic(
    client: &reqwest::Client,
    topic: &Topic,
    language: &str,
    country: &str,
) -> Result<Vec<NewsItem>> {
    let url = feed_url(topic, language, country);

    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|err| Error::http(PROVIDER, err))?;

    let status = response.status();
    if !status.is_success() {
        return Err(Error::status(PROVIDER, status));
    }

    let body = response
        .text()
        .await
        .map_err(|err| Error::http(PROVIDER, err))?;

    parse_rss(&body, topic)
}

fn feed_url(topic: &Topic, language: &str, country: &str) -> String {
    let lang = language.split(['-', '_']).next().unwrap_or("en");
    let params = format!("hl={language}&gl={country}&ceid={country}:{lang}");

    match topic {
        Topic::World => format!("{BASE_URL}/headlines/section/topic/WORLD?{params}"),
        // National feeds only exist in the country's own edition language;
        // e.g. NL:en is empty while NL:nl carries NOS/Telegraaf.
        Topic::Local => {
            let local_lang = crate::locale::local_language(country);
            format!(
                "{BASE_URL}/headlines/section/topic/NATION?hl={local_lang}&gl={country}&ceid={country}:{local_lang}"
            )
        }
        Topic::Business => format!("{BASE_URL}/headlines/section/topic/BUSINESS?{params}"),
        Topic::Technology => format!("{BASE_URL}/headlines/section/topic/TECHNOLOGY?{params}"),
        Topic::Sports => format!("{BASE_URL}/headlines/section/topic/SPORTS?{params}"),
        Topic::Science => format!("{BASE_URL}/headlines/section/topic/SCIENCE?{params}"),
        Topic::Health => format!("{BASE_URL}/headlines/section/topic/HEALTH?{params}"),
        Topic::Entertainment => {
            format!("{BASE_URL}/headlines/section/topic/ENTERTAINMENT?{params}")
        }
        Topic::Ai => format!(
            "{BASE_URL}/search?q={}&{params}",
            urlencode("artificial intelligence")
        ),
        Topic::Custom(query) => format!("{BASE_URL}/search?q={}&{params}", urlencode(query)),
        // Subreddit topics are dispatched to the Reddit provider before
        // reaching this function; searching the name is a safe fallback.
        Topic::Subreddit(name) => format!("{BASE_URL}/search?q={}&{params}", urlencode(name)),
    }
}

pub(crate) fn urlencode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            b' ' => encoded.push('+'),
            _ => {
                encoded.push('%');
                encoded.push_str(&format!("{byte:02X}"));
            }
        }
    }
    encoded
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Title,
    Link,
    Guid,
    PubDate,
    Source,
}

#[derive(Default)]
struct PartialItem {
    title: String,
    link: String,
    guid: String,
    pub_date: String,
    source: String,
}

fn parse_rss(xml: &str, topic: &Topic) -> Result<Vec<NewsItem>> {
    let mut reader = Reader::from_str(xml);

    let mut items = Vec::new();
    let mut in_item = false;
    let mut field: Option<Field> = None;
    let mut current = PartialItem::default();

    loop {
        match reader.read_event() {
            Ok(Event::Start(start)) => match start.local_name().as_ref() {
                b"item" => {
                    in_item = true;
                    current = PartialItem::default();
                }
                b"title" if in_item => field = Some(Field::Title),
                b"link" if in_item => field = Some(Field::Link),
                b"guid" if in_item => field = Some(Field::Guid),
                b"pubDate" if in_item => field = Some(Field::PubDate),
                b"source" if in_item => field = Some(Field::Source),
                _ => field = None,
            },
            Ok(Event::End(end)) => {
                if end.local_name().as_ref() == b"item" {
                    in_item = false;
                    if let Some(item) = finish_item(std::mem::take(&mut current), topic) {
                        items.push(item);
                    }
                }
                field = None;
            }
            Ok(Event::Text(text)) => {
                if let Some(field) = field {
                    let value = text.xml_content().unwrap_or_default();
                    append_field(&mut current, field, &value);
                }
            }
            Ok(Event::CData(data)) => {
                if let Some(field) = field {
                    let value = String::from_utf8_lossy(data.as_ref()).into_owned();
                    append_field(&mut current, field, &value);
                }
            }
            Ok(Event::GeneralRef(entity)) => {
                if let Some(field) = field
                    && let Some(resolved) = resolve_entity(&entity)
                {
                    append_field(&mut current, field, &resolved);
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(err) => return Err(Error::parse(PROVIDER, err.to_string())),
        }
    }

    if items.is_empty() && !xml.contains("<rss") {
        return Err(Error::parse(PROVIDER, "response is not an RSS document"));
    }

    Ok(items)
}

/// Resolves character references and the XML predefined entities; unknown
/// entities are dropped.
pub(crate) fn resolve_entity(entity: &quick_xml::events::BytesRef<'_>) -> Option<String> {
    if let Ok(Some(ch)) = entity.resolve_char_ref() {
        return Some(ch.to_string());
    }

    match entity.decode().ok()?.as_ref() {
        "amp" => Some(String::from("&")),
        "lt" => Some(String::from("<")),
        "gt" => Some(String::from(">")),
        "quot" => Some(String::from("\"")),
        "apos" => Some(String::from("'")),
        _ => None,
    }
}

fn append_field(item: &mut PartialItem, field: Field, value: &str) {
    let target = match field {
        Field::Title => &mut item.title,
        Field::Link => &mut item.link,
        Field::Guid => &mut item.guid,
        Field::PubDate => &mut item.pub_date,
        Field::Source => &mut item.source,
    };
    target.push_str(value);
}

fn finish_item(partial: PartialItem, topic: &Topic) -> Option<NewsItem> {
    let link = partial.link.trim().to_owned();
    let raw_title = partial.title.trim();
    if link.is_empty() || raw_title.is_empty() {
        return None;
    }

    let source = {
        let trimmed = partial.source.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    };
    let title = strip_source_suffix(raw_title, source.as_deref());

    let guid = partial.guid.trim();
    let id = if guid.is_empty() {
        link.clone()
    } else {
        guid.to_owned()
    };

    let published = DateTime::parse_from_rfc2822(partial.pub_date.trim())
        .ok()
        .map(|date| date.with_timezone(&Utc));

    Some(NewsItem {
        id,
        title,
        link,
        source,
        topic: topic.clone(),
        published,
    })
}

/// Google News titles carry a trailing " - Outlet" suffix duplicating the
/// `<source>` element; strip it when it matches.
fn strip_source_suffix(title: &str, source: Option<&str>) -> String {
    if let Some(source) = source {
        for separator in [" - ", " – ", " | "] {
            if let Some(stripped) = title.strip_suffix(&format!("{separator}{source}")) {
                return stripped.trim_end().to_owned();
            }
        }
    }
    title.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel><title>Top stories</title>
<item>
  <title>Big thing happened - Example News</title>
  <link>https://example.com/article</link>
  <guid isPermaLink="false">abc123</guid>
  <pubDate>Tue, 07 Jul 2026 14:02:00 GMT</pubDate>
  <source url="https://example.com">Example News</source>
</item>
<item>
  <title>Second headline &amp; more</title>
  <link>https://example.org/story</link>
</item>
</channel></rss>"#;

    #[test]
    fn parses_items() {
        let items = parse_rss(SAMPLE, &Topic::World).unwrap_or_default();
        assert_eq!(items.len(), 2);

        assert_eq!(items[0].title, "Big thing happened");
        assert_eq!(items[0].id, "abc123");
        assert_eq!(items[0].source.as_deref(), Some("Example News"));
        assert!(items[0].published.is_some());

        assert_eq!(items[1].title, "Second headline & more");
        assert_eq!(items[1].id, "https://example.org/story");
        assert_eq!(items[1].source, None);
    }

    #[test]
    fn rejects_non_rss() {
        assert!(parse_rss("<html><body>captcha</body></html>", &Topic::World).is_err());
    }

    #[test]
    fn encodes_search_queries() {
        let url = feed_url(&Topic::Custom(String::from("formula 1")), "en-US", "US");
        assert!(url.contains("q=formula+1"));
        assert!(url.contains("ceid=US:en"));
    }

    #[test]
    fn local_topic_uses_country_edition() {
        let url = feed_url(&Topic::Local, "en-US", "NL");
        assert!(url.contains("hl=nl"));
        assert!(url.contains("ceid=NL:nl"));

        let world = feed_url(&Topic::World, "en-US", "NL");
        assert!(world.contains("hl=en-US"));
    }
}
