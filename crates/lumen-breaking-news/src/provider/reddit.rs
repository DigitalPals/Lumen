//! Reddit subreddit feeds via the official Atom endpoint.
//!
//! Reddit blocks anonymous access to its `.json` listings (HTTP 403) but
//! keeps the `.rss` feeds open for feed readers, so this provider parses
//! the Atom feed of a subreddit's ranked listing. Feeds sharing a sort
//! mode are fetched as one combined "multireddit" listing to stay within
//! the anonymous per-IP rate limit, whose `x-ratelimit-*` response
//! headers are reported back to the caller for pacing. Link posts carry
//! the external article URL inside the entry's content HTML as the
//! `[link]` anchor; self posts fall back to the Reddit comments page.

use std::time::Duration;

use chrono::{DateTime, Utc};
use quick_xml::{Reader, events::Event};

use crate::{
    error::{Error, Result},
    types::{NewsItem, SortMode},
};

const PROVIDER: &str = "Reddit";
// Reddit's API etiquette asks for a unique user agent with platform,
// app id, an accurate version, and a contact; unidentified clients get
// stricter rate limits. The version tracks the workspace release so
// Reddit can tell releases apart.
const USER_AGENT: &str = concat!(
    "linux:lumen-shell:v",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/lumen-rs/lumen)"
);

/// Reddit's anonymous rate-limit bookkeeping, sent as headers on every
/// `.rss` response — including 429s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RateLimit {
    /// Approximate requests left in the current window.
    pub remaining: f64,
    /// Seconds until the current window resets.
    pub reset: u64,
}

impl RateLimit {
    fn from_headers(headers: &reqwest::header::HeaderMap) -> Option<Self> {
        let remaining = header(headers, "x-ratelimit-remaining")?
            .parse::<f64>()
            .ok()?;
        let reset = header(headers, "x-ratelimit-reset")?.parse::<f64>().ok()?;
        Some(Self {
            remaining,
            reset: reset.clamp(0.0, 600.0) as u64,
        })
    }
}

fn header<'a>(headers: &'a reqwest::header::HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok().map(str::trim)
}

/// Extracts the `Retry-After` header of a 429 response, clamped to a
/// sane range.
fn retry_after(response: &reqwest::Response) -> Option<Duration> {
    let seconds = header(response.headers(), "retry-after")?
        .parse::<u64>()
        .ok()?;
    Some(Duration::from_secs(seconds.clamp(1, 600)))
}

fn status_error(response: &reqwest::Response) -> Error {
    let status = response.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        // Prefer Retry-After; Reddit omits it on many 429s but still
        // sends the rate-limit reset header, which marks when the
        // current window opens again.
        let wait = retry_after(response).or_else(|| {
            RateLimit::from_headers(response.headers())
                .map(|limit| Duration::from_secs(limit.reset.clamp(1, 600)))
        });
        Error::rate_limited(PROVIDER, wait)
    } else {
        Error::status(PROVIDER, status)
    }
}

/// A fetched listing plus the rate-limit bookkeeping Reddit sent along.
#[derive(Debug)]
pub struct FetchedFeed {
    /// Parsed headlines, each attributed to its own subreddit.
    pub items: Vec<NewsItem>,
    /// Rate-limit headers from the response, when Reddit sent them.
    pub rate_limit: Option<RateLimit>,
}

/// Fetches one ranked listing for several subreddits as a single
/// combined ("multireddit") Atom feed. Batching subreddits into one
/// request keeps the per-refresh request count within what Reddit's
/// anonymous per-IP rate limit can sustain.
///
/// # Errors
///
/// Returns an error when the request fails, Reddit answers with a
/// non-success status (429 when rate-limited), or the response is not a
/// parseable Atom document.
pub async fn fetch_subreddits(
    client: &reqwest::Client,
    subreddits: &[String],
    sort: SortMode,
) -> Result<FetchedFeed> {
    let names = subreddits
        .iter()
        .map(|name| sanitize_subreddit(name))
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>()
        .join("+");
    // A combined listing shares one limit across all its subreddits;
    // scale it so each keeps roughly its solo share.
    let limit = (25 * subreddits.len().max(1)).min(100);
    let listing = match sort {
        SortMode::Hot => format!("hot/.rss?limit={limit}"),
        SortMode::Rising => format!("rising/.rss?limit={limit}"),
        SortMode::TopHour => format!("top/.rss?t=hour&limit={limit}"),
        SortMode::TopDay => format!("top/.rss?t=day&limit={limit}"),
        SortMode::New => format!("new/.rss?limit={limit}"),
    };
    let url = format!("https://www.reddit.com/r/{names}/{listing}");

    let response = client
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .send()
        .await
        .map_err(|err| Error::http(PROVIDER, err))?;

    let rate_limit = RateLimit::from_headers(response.headers());
    if !response.status().is_success() {
        return Err(status_error(&response));
    }

    let body = response
        .text()
        .await
        .map_err(|err| Error::http(PROVIDER, err))?;

    let items = parse_atom(&body)?;
    Ok(FetchedFeed { items, rate_limit })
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
pub async fn search_subreddits(client: &reqwest::Client, query: &str) -> Result<Vec<Subreddit>> {
    let url = format!(
        "https://www.reddit.com/subreddits/search.rss?q={}&limit=10",
        urlencode(query)
    );

    let response = client
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .send()
        .await
        .map_err(|err| Error::http(PROVIDER, err))?;

    if !response.status().is_success() {
        return Err(status_error(&response));
    }

    let body = response
        .text()
        .await
        .map_err(|err| Error::http(PROVIDER, err))?;

    parse_subreddit_search(&body)
}

fn urlencode(value: &str) -> String {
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

/// Resolves character references and the XML predefined entities; unknown
/// entities are dropped.
fn resolve_entity(entity: &quick_xml::events::BytesRef<'_>) -> Option<String> {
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
                if in_title && let Some(resolved) = resolve_entity(&entity) {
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
pub(crate) fn sanitize_subreddit(input: &str) -> String {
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

fn parse_atom(xml: &str) -> Result<Vec<NewsItem>> {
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
                    if let Some(item) = finish_entry(std::mem::take(&mut current)) {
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

fn finish_entry(entry: PartialEntry) -> Option<NewsItem> {
    let title = entry.title.trim().to_owned();
    let comments_link = entry.comments_link.trim().to_owned();
    if title.is_empty() || comments_link.is_empty() {
        return None;
    }

    // The entry's subreddit is named only in its links; deriving it per
    // entry keeps combined multi-subreddit listings attributable.
    let subreddit = subreddit_from_url(&comments_link).unwrap_or_default();

    let external = extract_external_link(&entry.content).filter(|url| url != &comments_link);
    let link = external.clone().unwrap_or_else(|| comments_link.clone());
    let source = external.as_deref().and_then(domain_of);
    let excerpt = extract_excerpt(&entry.content);

    let id = {
        let trimmed = entry.id.trim();
        if trimmed.is_empty() {
            comments_link.clone()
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
        comments: comments_link,
        source,
        subreddit,
        published,
        excerpt,
    })
}

/// Longest excerpt kept for the dropdown preview, in characters.
const EXCERPT_MAX_CHARS: usize = 500;

/// Extracts the self-text body from an entry's content HTML as plain
/// text. Reddit wraps it in `<!-- SC_OFF --><div class="md">…</div>
/// <!-- SC_ON -->`; link posts carry no such block.
fn extract_excerpt(content_html: &str) -> Option<String> {
    let start = content_html.find("<!-- SC_OFF -->")?;
    let end = content_html[start..].find("<!-- SC_ON -->")? + start;
    // Only block-level boundaries become whitespace; inline tags like
    // <em> must not split words.
    let block = content_html[start..end]
        .replace("</p>", "</p> ")
        .replace("</li>", "</li> ")
        .replace("<br", " <br");

    let mut text = String::new();
    let mut in_tag = false;
    for ch in block.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            ch if !in_tag => text.push(ch),
            _ => {}
        }
    }

    let text = decode_html_entities(&text);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return None;
    }

    if text.chars().count() > EXCERPT_MAX_CHARS {
        let truncated: String = text.chars().take(EXCERPT_MAX_CHARS).collect();
        Some(format!("{}…", truncated.trim_end()))
    } else {
        Some(text)
    }
}

/// Decodes the HTML entities Reddit emits in self-text markup.
fn decode_html_entities(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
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
  <content type="html">&lt;!-- SC_OFF --&gt;&lt;div class="md"&gt;&lt;p&gt;What does everyone think about &amp;amp;
  the latest &lt;em&gt;news&lt;/em&gt;?&lt;/p&gt;&lt;/div&gt;&lt;!-- SC_ON --&gt; submitted by /u/x</content>
</entry>
</feed>"#;

    #[test]
    fn parses_link_posts_with_external_url() {
        let items = parse_atom(SAMPLE).unwrap_or_default();
        assert_eq!(items.len(), 2);

        assert_eq!(items[0].id, "t3_abc123");
        assert_eq!(items[0].link, "https://www.reuters.com/article/big");
        assert_eq!(
            items[0].comments,
            "https://www.reddit.com/r/worldnews/comments/abc123/something_big/"
        );
        assert_eq!(items[0].source.as_deref(), Some("reuters.com"));
        assert_eq!(items[0].subreddit, "worldnews");
        assert_eq!(items[0].excerpt, None);
        assert!(items[0].published.is_some());

        assert_eq!(
            items[1].link,
            "https://www.reddit.com/r/worldnews/comments/self1/discussion/"
        );
        assert_eq!(items[1].link, items[1].comments);
        assert_eq!(items[1].source, None);
        assert_eq!(
            items[1].excerpt.as_deref(),
            Some("What does everyone think about & the latest news?")
        );
    }

    #[test]
    fn truncates_long_excerpts() {
        let body = "word ".repeat(200);
        let content = format!("<!-- SC_OFF --><div class=\"md\"><p>{body}</p></div><!-- SC_ON -->");
        let excerpt = extract_excerpt(&content).unwrap_or_default();
        assert!(excerpt.chars().count() <= EXCERPT_MAX_CHARS + 1);
        assert!(excerpt.ends_with('…'));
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
        assert!(parse_atom("<html>blocked</html>").is_err());
    }

    #[test]
    fn attributes_entries_to_their_own_subreddit() {
        const MULTI: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
<entry>
  <id>t3_one</id>
  <title>From rust</title>
  <updated>2026-07-10T08:30:00+00:00</updated>
  <link href="https://www.reddit.com/r/rust/comments/one/from_rust/" />
</entry>
<entry>
  <id>t3_two</id>
  <title>From linux</title>
  <updated>2026-07-10T08:00:00+00:00</updated>
  <link href="https://www.reddit.com/r/linux/comments/two/from_linux/" />
</entry>
</feed>"#;

        let items = parse_atom(MULTI).unwrap_or_default();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].subreddit, "rust");
        assert_eq!(items[1].subreddit, "linux");
    }

    #[test]
    fn parses_rate_limit_headers() {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            "x-ratelimit-used",
            reqwest::header::HeaderValue::from_static("12.0"),
        );
        headers.insert(
            "x-ratelimit-remaining",
            reqwest::header::HeaderValue::from_static("0.0"),
        );
        headers.insert(
            "x-ratelimit-reset",
            reqwest::header::HeaderValue::from_static("37"),
        );

        let limit = RateLimit::from_headers(&headers);
        assert_eq!(
            limit,
            Some(RateLimit {
                remaining: 0.0,
                reset: 37
            })
        );
        assert_eq!(
            RateLimit::from_headers(&reqwest::header::HeaderMap::new()),
            None
        );
    }

    #[test]
    fn encodes_search_queries() {
        assert_eq!(urlencode("formula 1"), "formula+1");
        assert_eq!(urlencode("a&b"), "a%26b");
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
