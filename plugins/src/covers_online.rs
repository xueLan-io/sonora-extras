//! 在线封面检索与图片下载（Apple Music 公开搜索 + 网易云公开接口）。
//! 候选打分/排序保留在核心；本模块只负责抓取与来源白名单校验。

use serde_json::{json, Value};
use std::io::Read;
use std::time::Duration;

const MAX_IMAGE: u64 = 8 * 1024 * 1024;

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("Sonora/0.5 (local music player)")
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())
}

fn json(client: &reqwest::blocking::Client, url: &str, query: &[(&str, String)]) -> Result<Value, String> {
    let response = client
        .get(url)
        .query(query)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let bytes = read_limited(response, 2 * 1024 * 1024)?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

fn read_limited(reader: impl Read, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err("响应超过大小上限".into());
    }
    Ok(bytes)
}

/// 图片地址仅允许两个公开来源的 HTTPS 主机，防止把下载器变成任意代理。
fn trusted_image(url: &url::Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none_or(|port| port == 443)
        && url.host_str().is_some_and(|host| {
            host.ends_with(".mzstatic.com") || {
                let prefix = host.strip_suffix(".music.126.net").unwrap_or("");
                prefix
                    .strip_prefix('p')
                    .is_some_and(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
            }
        })
}

fn apple(client: &reqwest::blocking::Client, term: &str, country: &str) -> Result<Vec<Value>, String> {
    let value = json(
        client,
        "https://itunes.apple.com/search",
        &[
            ("term", term.into()),
            ("country", country.into()),
            ("entity", "song".into()),
            ("limit", "25".into()),
        ],
    )?;
    Ok(value["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let raw = row["artworkUrl100"].as_str()?;
            let url = url::Url::parse(raw).ok()?;
            trusted_image(&url).then(|| {
                json!({
                    "title": row["trackName"].as_str().unwrap_or(""),
                    "artist": row["artistName"].as_str().unwrap_or(""),
                    "album": row["collectionName"].as_str().unwrap_or(""),
                    "url": url.as_str().replace("/100x100bb.jpg", "/600x600bb.jpg"),
                    "page": row["trackViewUrl"].as_str().unwrap_or(""),
                    "duration_ms": row["trackTimeMillis"].as_u64().unwrap_or(0),
                    "provider": format!("Apple Music · {country}"),
                })
            })
        })
        .collect())
}

fn netease(client: &reqwest::blocking::Client, term: &str) -> Result<Vec<Value>, String> {
    let value = json(
        client,
        "https://music.163.com/api/search/get/",
        &[
            ("s", term.into()),
            ("type", "1".into()),
            ("limit", "12".into()),
        ],
    )?;
    if value["code"].as_u64() != Some(200) {
        return Err("服务暂不可用".into());
    }
    let ids: Vec<_> = value["result"]["songs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["id"].as_u64())
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let detail = json(
        client,
        "https://music.163.com/api/song/detail/",
        &[(
            "ids",
            serde_json::to_string(&ids).map_err(|e| e.to_string())?,
        )],
    )?;
    if detail["code"].as_u64() != Some(200) {
        return Err("歌曲详情暂不可用".into());
    }
    Ok(detail["songs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let raw = row["album"]["picUrl"].as_str()?;
            let url = url::Url::parse(&raw.replacen("http://", "https://", 1)).ok()?;
            trusted_image(&url).then(|| {
                json!({
                    "title": row["name"].as_str().unwrap_or(""),
                    "artist": row["artists"].as_array().into_iter().flatten()
                        .filter_map(|a| a["name"].as_str()).collect::<Vec<_>>().join(" / "),
                    "album": row["album"]["name"].as_str().unwrap_or(""),
                    "url": url.to_string(),
                    "page": format!("https://music.163.com/#/song?id={}", row["id"]),
                    "duration_ms": row["duration"].as_u64().unwrap_or(0),
                    "provider": "网易云音乐",
                })
            })
        })
        .collect())
}

/// `covers_search {title, artist, album, duration_ms, source}` →
/// `{candidates, warnings}`（不含打分；排序与去重由核心完成）。
pub fn search(request: &Value) -> Result<Value, String> {
    let title = request["title"].as_str().unwrap_or("");
    let artist = request["artist"].as_str().unwrap_or("");
    let album = request["album"].as_str().unwrap_or("");
    let duration_ms = request["duration_ms"].as_u64().unwrap_or(0);
    let source = request["source"].as_str().unwrap_or("all");
    if title.trim().is_empty() || title.chars().count() > 200 || artist.chars().count() > 200 {
        return Err("请填写歌名，歌名与歌手各不超过 200 字".into());
    }
    if !["all", "apple", "netease"].contains(&source) {
        return Err("未知封面来源".into());
    }
    let client = client()?;
    let term = format!("{} {}", title.trim(), artist.trim());
    let results = std::thread::scope(|scope| {
        let mut tasks = Vec::new();
        if source != "netease" {
            for country in ["JP", "CN", "US"] {
                let client = &client;
                let term = &term;
                tasks.push((
                    format!("Apple Music · {country}"),
                    scope.spawn(move || apple(client, term, country)),
                ));
            }
        }
        if source != "apple" {
            let client = &client;
            let term = &term;
            tasks.push((
                "网易云音乐".to_string(),
                scope.spawn(move || netease(client, term)),
            ));
        }
        tasks
            .into_iter()
            .map(|(name, task)| {
                (
                    name,
                    task.join().unwrap_or_else(|_| Err("搜索线程中断".into())),
                )
            })
            .collect::<Vec<_>>()
    });
    let mut candidates = Vec::new();
    let mut warnings = Vec::new();
    for (source, rows) in results {
        match rows {
            Ok(rows) => candidates.extend(rows),
            Err(e) => warnings.push(format!("{source}：{e}")),
        }
    }
    Ok(json!({"candidates": candidates, "warnings": warnings, "requested": {
        "title": title, "artist": artist, "album": album, "duration_ms": duration_ms, "source": source,
    }}))
}

/// `covers_fetch {url}` → `{bytes_base64}`（JPEG/PNG，≤8 MiB）。
pub fn fetch(request: &Value) -> Result<Value, String> {
    let raw = request["url"].as_str().unwrap_or("");
    let url = url::Url::parse(raw).map_err(|e| e.to_string())?;
    if !trusted_image(&url) {
        return Err("封面地址不是受支持的图片来源".into());
    }
    let response = client()?
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let bytes = read_limited(response, MAX_IMAGE)?;
    let ok = bytes.len() >= 32
        && (bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.starts_with(b"\xff\xd8\xff"));
    if !ok {
        return Err("封面内容不是 JPEG 或 PNG 图片".into());
    }
    use base64::Engine as _;
    Ok(json!({"bytes_base64": base64::engine::general_purpose::STANDARD.encode(bytes)}))
}
