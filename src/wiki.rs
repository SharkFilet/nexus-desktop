use serde::Deserialize;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct WikiHit {
    pub title: String,
    pub path: String,
}

#[derive(Debug, Clone)]
pub struct WikiArticle {
    pub title: String,
    pub path: String,
    pub text: String,
}

#[derive(Debug, Deserialize)]
struct KiwixSuggestItem {
    #[serde(default)]
    value: String,
    #[serde(default)]
    path: String,
}

pub fn discover_book(base_url: &str) -> Result<String, String> {
    let url = format!("{}/catalog/v2/entries?count=-1", base_url.trim_end_matches('/'));
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(4))
        .build();
    let body = agent
        .get(&url)
        .call()
        .map_err(|e| format!("Offline Wiki unreachable at {}: {}", base_url, e))?
        .into_string()
        .map_err(|e| format!("Offline Wiki read failed: {}", e))?;

    for line in body.lines() {
        if let Some(pos) = line.find("/content/") {
            let rest = &line[pos + "/content/".len()..];
            if let Some(end) = rest.find('"') {
                let book = rest[..end].trim_matches('/');
                if !book.is_empty() {
                    return Ok(book.to_string());
                }
            }
        }
    }
    Err("No ZIM book found in Kiwix catalog".to_string())
}

pub fn search_wiki(base_url: &str, book: &str, query: &str) -> Result<Vec<WikiHit>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(vec![]);
    }
    let encoded = url_encode(q);
    let url = format!(
        "{}/suggest?content={}&term={}&count=15",
        base_url.trim_end_matches('/'),
        book,
        encoded
    );
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(4))
        .build();
    let resp = agent
        .get(&url)
        .call()
        .map_err(|e| format!("Wiki search error: {}", e))?;
    let items: Vec<KiwixSuggestItem> = resp
        .into_json()
        .map_err(|e| format!("Wiki JSON parse error: {}", e))?;

    Ok(items
        .into_iter()
        .filter(|it| !it.path.is_empty())
        .map(|it| WikiHit {
            title: if it.value.is_empty() {
                it.path.replace('_', " ")
            } else {
                it.value
            },
            path: it.path,
        })
        .collect())
}

pub fn fetch_article(base_url: &str, book: &str, path: &str, title: &str) -> Result<WikiArticle, String> {
    let clean_path = path.trim_start_matches('/');
    let url = format!(
        "{}/content/{}/{}",
        base_url.trim_end_matches('/'),
        book,
        clean_path
    );
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(6))
        .build();
    let html = agent
        .get(&url)
        .call()
        .map_err(|e| format!("Failed loading article: {}", e))?
        .into_string()
        .map_err(|e| format!("Article decode error: {}", e))?;

    let text = clean_wiki_html(&html);
    Ok(WikiArticle {
        title: title.to_string(),
        path: clean_path.to_string(),
        text,
    })
}

fn clean_wiki_html(html: &str) -> String {
    let mut no_scripts = String::with_capacity(html.len());
    let lower = html.to_lowercase();
    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if lower[i..].starts_with("<script") {
            if let Some(end) = lower[i..].find("</script>") {
                i += end + 9;
                continue;
            }
        } else if lower[i..].starts_with("<style") {
            if let Some(end) = lower[i..].find("</style>") {
                i += end + 8;
                continue;
            }
        }
        if let Some(ch) = html[i..].chars().next() {
            no_scripts.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    let mut plain = String::with_capacity(no_scripts.len() / 2);
    let mut in_tag = false;
    let mut tag_buf = String::new();
    for ch in no_scripts.chars() {
        match ch {
            '<' => {
                in_tag = true;
                tag_buf.clear();
            }
            '>' => {
                in_tag = false;
                let t = tag_buf.trim().to_ascii_lowercase();
                if t.starts_with("p")
                    || t.starts_with("/p")
                    || t.starts_with("h1")
                    || t.starts_with("h2")
                    || t.starts_with("h3")
                    || t.starts_with("li")
                    || t.starts_with("br")
                    || t.starts_with("/div")
                {
                    plain.push('\n');
                } else {
                    plain.push(' ');
                }
            }
            _ if in_tag => tag_buf.push(ch),
            _ => plain.push(ch),
        }
    }

    let decoded = plain
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");

    decoded
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .take(350)
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn url_encode(input: &str) -> String {
    let mut out = String::new();
    for b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
