//! Reddit subreddit feeds via the official Atom endpoint.
//!
//! Reddit blocks anonymous access to its `.json` listings (HTTP 403) but
//! keeps the `.rss` feeds open for feed readers, so this provider parses
//! the Atom feed of a subreddit's hot listing. Link posts carry the
//! external article URL inside the entry's content HTML as the `[link]`
//! anchor; self posts fall back to the Reddit comments page.

use chrono::{DateTime, Utc};
use quick_xml::{Reader, events::Event};

use crate::{
    error::{Error, Result},
    types::{NewsItem, Topic},
};

const PROVIDER: &str = "Reddit";
const USER_AGENT: &str = "linux:lumen-shell (breaking-news bar module)";

/// Fetches the hot listing of a subreddit as Atom.
///
/// # Errors
///
/// Returns an error when the request fails, Reddit answers with a
/// non-success status (429 when rate-limited), or the response is not a
/// parseable Atom document.
pub async fn fetch_subreddit(
    client: &reqwest::Client,
    subreddit: &str,
    topic: &Topic,
) -> Result<Vec<NewsItem>> {
    let name = sanitize_subreddit(subreddit);
    let url = format!("https://www.reddit.com/r/{name}/hot/.rss?limit=25");

    let response = client
        .get(&url)
        .header("User-Agent", USER_AGENT)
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

    parse_atom(&body, topic)
}

/// A subreddit found via [`search_subreddits`].
#[derive(Debug, Clone, PartialEq)]
pub struct Subreddit {
    /// Name as used in the feed URL (e.g. "worldnews").
    pub name: String,
    /// Human-readable title (e.g. "World News").
    pub title: String,
}

/// Searches Reddit for subreddits matching a query, via the anonymous
/// Atom search feed.
///
/// # Errors
///
/// Returns an error when the request fails, Reddit answers with a
/// non-success status, or the response is not a parseable Atom document.
pub async fn search_subreddits(
    client: &reqwest::Client,
    query: &str,
) -> Result<Vec<Subreddit>> {
    let url = format!(
        "https://www.reddit.com/subreddits/search.rss?q={}&limit=10",
        super::google_news::urlencode(query)
    );

    let response = client
        .get(&url)
        .header("User-Agent", USER_AGENT)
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

    parse_subreddit_search(&body)
}

fn parse_subreddit_search(xml: &str) -> Result<Vec<Subreddit>> {
    let mut reader = Reader::from_str(xml);

    let mut results = Vec::new();
    let mut in_entry = false;
    let mut in_title = false;
    let mut title = String::new();
    let mut link = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(start)) => match start.local_name().as_ref() {
                b"entry" => {
                    in_entry = true;
                    title.clear();
                    link.clear();
                }
                b"title" if in_entry => in_title = true,
                b"link" if in_entry => {
                    if let Some(href) = attribute(&start, b"href") {
                        link = href;
                    }
                }
                _ => in_title = false,
            },
            Ok(Event::Empty(empty)) => {
                if in_entry
                    && empty.local_name().as_ref() == b"link"
                    && let Some(href) = attribute(&empty, b"href")
                {
                    link = href;
                }
            }
            Ok(Event::End(end)) => {
                if end.local_name().as_ref() == b"entry" {
                    in_entry = false;
                    if let Some(name) = subreddit_from_url(&link) {
                        results.push(Subreddit {
                            name,
                            title: title.trim().to_owned(),
                        });
                    }
                }
                in_title = false;
            }
            Ok(Event::Text(text)) => {
                if in_title {
                    title.push_str(&text.xml_content().unwrap_or_default());
                }
            }
            Ok(Event::GeneralRef(entity)) => {
                if in_title
                    && let Some(resolved) = super::google_news::resolve_entity(&entity)
                {
                    title.push_str(&resolved);
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(err) => return Err(Error::parse(PROVIDER, err.to_string())),
        }
    }

    if results.is_empty() && !xml.contains("<feed") {
        return Err(Error::parse(PROVIDER, "response is not an Atom document"));
    }

    Ok(results)
}

/// Extracts "worldnews" from "https://www.reddit.com/r/worldnews/".
fn subreddit_from_url(url: &str) -> Option<String> {
    let (_, after) = url.split_once("/r/")?;
    let name = after.split('/').next()?;
    (!name.is_empty()).then(|| name.to_owned())
}

/// Accepts "worldnews", "r/worldnews", or "/r/worldnews" and keeps only
/// characters valid in (multi)reddit names.
fn sanitize_subreddit(input: &str) -> String {
    let trimmed = input.trim().trim_start_matches('/');
    let trimmed = trimmed.strip_prefix("r/").unwrap_or(trimmed);
    trimmed
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '+')
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Id,
    Title,
    Updated,
    Content,
}

#[derive(Default)]
struct PartialEntry {
    id: String,
    title: String,
    updated: String,
    comments_link: String,
    content: String,
}

fn parse_atom(xml: &str, topic: &Topic) -> Result<Vec<NewsItem>> {
    let mut reader = Reader::from_str(xml);

    let mut items = Vec::new();
    let mut in_entry = false;
    let mut field: Option<Field> = None;
    let mut current = PartialEntry::default();

    loop {
        match reader.read_event() {
            Ok(Event::Start(start)) => match start.local_name().as_ref() {
                b"entry" => {
                    in_entry = true;
                    current = PartialEntry::default();
                }
                b"id" if in_entry => field = Some(Field::Id),
                b"title" if in_entry => field = Some(Field::Title),
                b"updated" if in_entry => field = Some(Field::Updated),
                b"content" if in_entry => field = Some(Field::Content),
                b"link" if in_entry => {
                    field = None;
                    if let Some(href) = attribute(&start, b"href") {
                        current.comments_link = href;
                    }
                }
                _ => field = None,
            },
            Ok(Event::Empty(empty)) => {
                if in_entry
                    && empty.local_name().as_ref() == b"link"
                    && let Some(href) = attribute(&empty, b"href")
                {
                    current.comments_link = href;
                }
            }
            Ok(Event::End(end)) => {
                if end.local_name().as_ref() == b"entry" {
                    in_entry = false;
                    if let Some(item) = finish_entry(std::mem::take(&mut current), topic) {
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
                    && let Some(resolved) = super::google_news::resolve_entity(&entity)
                {
                    append_field(&mut current, field, &resolved);
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(err) => return Err(Error::parse(PROVIDER, err.to_string())),
        }
    }

    if items.is_empty() && !xml.contains("<feed") {
        return Err(Error::parse(PROVIDER, "response is not an Atom document"));
    }

    Ok(items)
}

fn attribute(start: &quick_xml::events::BytesStart<'_>, name: &[u8]) -> Option<String> {
    start
        .try_get_attribute(name)
        .ok()
        .flatten()
        .and_then(|attr| attr.unescape_value().ok())
        .map(|value| value.into_owned())
}

fn append_field(entry: &mut PartialEntry, field: Field, value: &str) {
    let target = match field {
        Field::Id => &mut entry.id,
        Field::Title => &mut entry.title,
        Field::Updated => &mut entry.updated,
        Field::Content => &mut entry.content,
    };
    target.push_str(value);
}

fn finish_entry(entry: PartialEntry, topic: &Topic) -> Option<NewsItem> {
    let title = entry.title.trim().to_owned();
    let comments_link = entry.comments_link.trim().to_owned();
    if title.is_empty() || comments_link.is_empty() {
        return None;
    }

    let external = extract_external_link(&entry.content).filter(|url| url != &comments_link);
    let link = external.clone().unwrap_or_else(|| comments_link.clone());
    let source = external.as_deref().and_then(domain_of);

    let id = {
        let trimmed = entry.id.trim();
        if trimmed.is_empty() {
            comments_link
        } else {
            trimmed.to_owned()
        }
    };

    let published = DateTime::parse_from_rfc3339(entry.updated.trim())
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

/// Extracts the `[link]` anchor target from an entry's content HTML,
/// which is the external article URL for link posts.
fn extract_external_link(content_html: &str) -> Option<String> {
    let marker = content_html.find(">[link]</a>")?;
    let before = &content_html[..marker];
    let href_start = before.rfind("href=\"")? + "href=\"".len();
    let href = &before[href_start..];
    let href_end = href.find('"')?;
    let url = &href[..href_end];
    url.starts_with("http").then(|| url.to_owned())
}

fn domain_of(url: &str) -> Option<String> {
    let without_scheme = url.split_once("//").map_or(url, |(_, rest)| rest);
    let host = without_scheme
        .split(['/', '?', '#'])
        .next()?
        .trim_start_matches("www.");
    let host = host.to_lowercase();
    (!host.is_empty() && !host.ends_with("reddit.com") && !host.ends_with("redd.it"))
        .then_some(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
<title>top scoring links : worldnews</title>
<entry>
  <id>t3_abc123</id>
  <title>Something big happened</title>
  <updated>2026-07-10T08:30:00+00:00</updated>
  <link href="https://www.reddit.com/r/worldnews/comments/abc123/something_big/" />
  <content type="html">&lt;table&gt; submitted by &lt;a href="https://www.reddit.com/user/x"&gt; /u/x &lt;/a&gt; &lt;span&gt;&lt;a href="https://www.reuters.com/article/big"&gt;[link]&lt;/a&gt;&lt;/span&gt; &lt;span&gt;&lt;a href="https://www.reddit.com/r/worldnews/comments/abc123/something_big/"&gt;[comments]&lt;/a&gt;&lt;/span&gt;</content>
</entry>
<entry>
  <id>t3_self1</id>
  <title>Discussion thread</title>
  <updated>2026-07-10T07:00:00+00:00</updated>
  <link href="https://www.reddit.com/r/worldnews/comments/self1/discussion/" />
  <content type="html">self post without external link</content>
</entry>
</feed>"#;

    #[test]
    fn parses_link_posts_with_external_url() {
        let topic = Topic::Subreddit(String::from("worldnews"));
        let items = parse_atom(SAMPLE, &topic).unwrap_or_default();
        assert_eq!(items.len(), 2);

        assert_eq!(items[0].id, "t3_abc123");
        assert_eq!(items[0].link, "https://www.reuters.com/article/big");
        assert_eq!(items[0].source.as_deref(), Some("reuters.com"));
        assert!(items[0].published.is_some());

        assert_eq!(
            items[1].link,
            "https://www.reddit.com/r/worldnews/comments/self1/discussion/"
        );
        assert_eq!(items[1].source, None);
    }

    #[test]
    fn sanitizes_subreddit_names() {
        assert_eq!(sanitize_subreddit(" r/worldnews "), "worldnews");
        assert_eq!(sanitize_subreddit("/r/nba"), "nba");
        assert_eq!(sanitize_subreddit("news+worldnews"), "news+worldnews");
        assert_eq!(sanitize_subreddit("evil/../path"), "evilpath");
    }

    #[test]
    fn rejects_non_atom() {
        let topic = Topic::Subreddit(String::from("x"));
        assert!(parse_atom("<html>blocked</html>", &topic).is_err());
    }

    const SEARCH_SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
<entry>
  <id>t5_2r0ol</id>
  <title>The Netherlands</title>
  <link href="https://www.reddit.com/r/Netherlands/" />
</entry>
<entry>
  <id>t5_kqz2g</id>
  <title>StudyInTheNetherlands</title>
  <link href="https://www.reddit.com/r/StudyInTheNetherlands/" />
</entry>
</feed>"#;

    #[test]
    fn parses_subreddit_search_results() {
        let results = parse_subreddit_search(SEARCH_SAMPLE).unwrap_or_default();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].name, "Netherlands");
        assert_eq!(results[0].title, "The Netherlands");
        assert_eq!(results[1].name, "StudyInTheNetherlands");
    }
}
