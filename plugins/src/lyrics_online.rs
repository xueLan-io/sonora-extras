//! 在线歌词检索与获取（用户主动触发；仅公开歌词端点）。

use serde_json::{json, Value};

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(12))
        // QQ 音乐 musicu.fcg 对 HTTP/2 请求返回 2001 空结果（反爬），HTTP/1.1 正常；
        // 其余端点对协议版本无感，统一锁 1.1。
        .http1_only()
        .user_agent("Sonora/0.5 (local music player)")
        .build()
        .map_err(|e| e.to_string())
}

/// 出站请求地址校验：仅允许 http/https 公网主机，拒绝 localhost、环回、
/// 私有与保留地址。所有端点都是固定常量，这里按约束统一设防。
fn validate_url(raw: &str) -> Result<(), String> {
    let url = url::Url::parse(raw).map_err(|_| "无效的请求地址".to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("仅允许 http/https 请求".into());
    }
    let Some(host) = url.host_str() else {
        return Err("请求地址缺少主机".into());
    };
    let host = host.trim_matches(['[', ']']).to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".localhost") || host.is_empty() {
        return Err("不允许请求本机地址".into());
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        // 只用稳定 API：环回/私有/链路本地/保留段一律拒绝。
        let rejected = match ip {
            std::net::IpAddr::V4(v4) => {
                let octets = v4.octets();
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_broadcast()
                    || v4.is_documentation()
                    || (octets[0] == 100 && (octets[1] & 0xc0) == 0x40) // 100.64/10 运营商共享段
                    || octets[0] >= 240 // 240/4 保留段
            }
            std::net::IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || (v6.segments()[0] & 0xffc0) == 0xfe80 // fe80::/10 链路本地
                    || (v6.segments()[0] & 0xfe00) == 0xfc00 // fc00::/7 唯一本地
                    || v6.to_ipv4_mapped().is_some_and(|v4| {
                        v4.is_loopback() || v4.is_private() || v4.is_link_local()
                    })
            }
        };
        if rejected {
            return Err("不允许请求私有或保留地址".into());
        }
    }
    Ok(())
}

fn json(client: &reqwest::blocking::Client, url: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    use std::io::Read;
    validate_url(url)?;
    let send = || {
        client
            .get(url)
            .query(query)
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())
    };
    let mut response = with_transient_retry(send)?;
    let mut bytes = Vec::new();
    response
        .take(2 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 2 * 1024 * 1024 {
        return Err("歌词响应过大".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

/// 瞬态故障退避重试：批量歌词任务会连续打出大量请求，公开源偶发限流/抖动
/// （LRCLIB 503、连接重置），一次短退避重试能救回大部分瞬时失败。
const TRANSIENT_RETRIES: usize = 1;
const RETRY_BACKOFF: Duration = Duration::from_millis(700);

fn with_transient_retry<T>(mut send: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    let mut last = Err("请求失败".into());
    for attempt in 0..=TRANSIENT_RETRIES {
        match send() {
            Ok(value) => return Ok(value),
            Err(error) => {
                if attempt < TRANSIENT_RETRIES {
                    std::thread::sleep(RETRY_BACKOFF);
                }
                last = Err(error);
            }
        }
    }
    last
}

fn lrclib(title: &str, artist: &str) -> Result<Vec<Value>, String> {
    let value = json(
        &client()?,
        "https://lrclib.net/api/search",
        &[("track_name", title), ("artist_name", artist)],
    )?;
    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .take(8)
        .filter_map(|v| {
            Some(json!({
                "provider": "LRCLIB",
                "id": v["id"].as_u64()?,
                "title": v["trackName"].as_str()?,
                "artist": v["artistName"].as_str().unwrap_or(""),
                "album": v["albumName"].as_str().unwrap_or(""),
                "duration_ms": (v["duration"].as_f64().unwrap_or(0.0) * 1000.0) as u64,
            }))
        })
        .collect())
}

fn netease(title: &str, artist: &str) -> Result<Vec<Value>, String> {
    let search = format!("{title} {artist}");
    let value = json(
        &client()?,
        "https://music.163.com/api/search/get/",
        &[("s", &search), ("type", "1"), ("limit", "8")],
    )?;
    if value["code"].as_i64() != Some(200) {
        return Err("服务暂时不可用".into());
    }
    Ok(value["result"]["songs"]
        .as_array()
        .into_iter()
        .flatten()
        .take(8)
        .filter_map(|v| {
            Some(json!({
                "provider": "网易云歌词",
                "id": v["id"].as_u64()?,
                "title": v["name"].as_str()?,
                "artist": v["artists"].as_array().into_iter().flatten()
                    .filter_map(|a| a["name"].as_str()).collect::<Vec<_>>().join(" / "),
                "album": v["album"]["name"].as_str().unwrap_or(""),
                "duration_ms": v["duration"].as_u64().unwrap_or(0),
            }))
        })
        .collect())
}

/// 酷狗歌词：公开歌词检索端点（krcs）按关键词返回候选，下载端点返回
/// 明文 LRC（base64）。本地缓存的 .krc 文件是另一套加密格式，不在此路径。
fn kugou(title: &str, artist: &str) -> Result<Vec<Value>, String> {
    let keyword = format!("{title} {artist}");
    let value = json(
        &client()?,
        "https://krcs.kugou.com/search",
        &[
            ("version", "1"),
            ("client", "pc"),
            ("keyword", &keyword),
            ("duration", ""),
            ("hash", ""),
        ],
    )?;
    Ok(value["candidates"]
        .as_array()
        .into_iter()
        .flatten()
        .take(8)
        .filter_map(|v| {
            Some(json!({
                "provider": "酷狗歌词",
                "id": v["id"].as_str()?.parse::<u64>().ok()?,
                "title": v["song"].as_str()?,
                "artist": v["singer"].as_str().unwrap_or(""),
                "album": v["albumname"].as_str().unwrap_or(""),
                "duration_ms": (v["duration"].as_f64().unwrap_or(0.0) * 1000.0) as u64,
                "token": v["accesskey"].as_str().unwrap_or(""),
            }))
        })
        .collect())
}

/// QQ 音乐：现行 musicu.fcg JSON 接口（POST）。腾讯系动漫/影视 OST 覆盖好；
/// qrc/crypt 关 0 时 lyric 字段为明文 LRC（base64），trans 为翻译 LRC。
const QQ_MUSIC_API: &str = "https://u.y.qq.com/cgi-bin/musicu.fcg";

fn fnv1a64(value: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn qq_post(client: &reqwest::blocking::Client, payload: Value) -> Result<Value, String> {
    use std::io::Read;
    validate_url(QQ_MUSIC_API)?;
    let send = || {
        client
            .post(QQ_MUSIC_API)
            .header("Referer", "https://y.qq.com/")
            .json(&payload)
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())
    };
    let mut response = with_transient_retry(send)?;
    let mut bytes = Vec::new();
    response
        .take(2 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 2 * 1024 * 1024 {
        return Err("歌词响应过大".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

/// 从 musicu.fcg 搜索响应映射候选；songmid 走 token 透传，id 仅为
/// FNV-1a 展示哈希（候选结构要求 u64，QQ 侧真正的检索键是 songmid）。
fn qq_candidates(value: &Value) -> Vec<Value> {
    value["req_1"]["data"]["body"]["song"]["list"]
        .as_array()
        .into_iter()
        .flatten()
        .take(8)
        .filter_map(|v| {
            let mid = v["mid"].as_str().or_else(|| v["songmid"].as_str())?;
            if mid.is_empty() || mid.len() > 64 {
                return None;
            }
            Some(json!({
                "provider": "QQ 音乐",
                "id": fnv1a64(mid),
                "title": v["name"].as_str().or_else(|| v["songname"].as_str())?,
                "artist": v["singer"].as_array().into_iter().flatten()
                    .filter_map(|a| a["name"].as_str()).collect::<Vec<_>>().join(" / "),
                "album": v["album"]["name"].as_str().unwrap_or(""),
                "duration_ms": (v["interval"].as_f64().unwrap_or(0.0) * 1000.0) as u64,
                "token": mid,
            }))
        })
        .collect()
}

fn qq(title: &str, artist: &str) -> Result<Vec<Value>, String> {
    let keyword = format!("{title} {artist}");
    let payload = serde_json::json!({"req_1": {
        "module": "music.search.SearchCgiService",
        "method": "DoSearchForQQMusicDesktop",
        "param": {"search_type": 0, "query": keyword, "page_num": 1, "num_per_page": 8},
    }});
    let value = qq_post(&client()?, payload)?;
    Ok(qq_candidates(&value))
}

/// `lyrics_search {title, artist}` → `{candidates, warnings}`。
/// 候选按与 `duration_ms`（可选）的时长差排序由核心完成。
pub fn search(request: &Value) -> Result<Value, String> {
    let title = request["title"].as_str().unwrap_or("").trim();
    let artist = request["artist"].as_str().unwrap_or("").trim();
    if title.is_empty() || title.chars().count() > 200 || artist.chars().count() > 200 {
        return Err("请填写歌名，歌名与歌手各不超过 200 字".into());
    }
    let (a, b, c, d) = std::thread::scope(|scope| {
        let a = scope.spawn(|| lrclib(title, artist));
        let b = scope.spawn(|| netease(title, artist));
        let c = scope.spawn(|| kugou(title, artist));
        let d = scope.spawn(|| qq(title, artist));
        (
            a.join().unwrap_or_else(|_| Err("查询失败".into())),
            b.join().unwrap_or_else(|_| Err("查询失败".into())),
            c.join().unwrap_or_else(|_| Err("查询失败".into())),
            d.join().unwrap_or_else(|_| Err("查询失败".into())),
        )
    });
    let mut candidates = Vec::new();
    let mut warnings = Vec::new();
    for (source, response) in [
        ("LRCLIB", a),
        ("网易云歌词", b),
        ("酷狗歌词", c),
        ("QQ 音乐", d),
    ] {
        match response {
            Ok(rows) => candidates.extend(rows),
            Err(e) => warnings.push(format!("{source}：{e}")),
        }
    }
    Ok(json!({"candidates": candidates, "warnings": warnings}))
}

/// `lyrics_fetch {provider, id}` → 原始歌词载荷（解析由核心完成）：
/// `{kind:"lrc","text"}` 或 `{kind:"netease","lrc","tlyric","yrc"}`。
pub fn fetch(request: &Value) -> Result<Value, String> {
    let provider = request["provider"].as_str().unwrap_or("");
    let Some(id) = request["id"].as_u64() else {
        return Err("缺少歌词 ID".into());
    };
    let client = client()?;
    match provider {
        "LRCLIB" => {
            let value = json(&client, &format!("https://lrclib.net/api/get/{id}"), &[])?;
            let text = value["syncedLyrics"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| value["plainLyrics"].as_str())
                .ok_or("该版本没有歌词")?;
            Ok(json!({"kind": "lrc", "text": text}))
        }
        "网易云歌词" => {
            let id = id.to_string();
            let value = json(
                &client,
                "https://music.163.com/api/song/lyric",
                &[("id", &id), ("lv", "-1"), ("tv", "-1"), ("yv", "-1")],
            )?;
            Ok(json!({
                "kind": "netease",
                "lrc": value["lrc"]["lyric"].as_str().unwrap_or(""),
                "tlyric": value["tlyric"]["lyric"].as_str().unwrap_or(""),
                "yrc": value["yrc"]["lyric"].as_str().unwrap_or(""),
            }))
        }
        "酷狗歌词" => {
            let accesskey = request["token"].as_str().unwrap_or("").trim();
            if accesskey.is_empty() || accesskey.len() > 128 {
                return Err("缺少酷狗歌词访问凭证，请重新搜索".into());
            }
            let id = id.to_string();
            let value = json(
                &client,
                "https://lyrics.kugou.com/download",
                &[
                    ("ver", "1"),
                    ("client", "pc"),
                    ("id", &id),
                    ("accesskey", accesskey),
                    ("fmt", "lrc"),
                    ("charset", "utf8"),
                ],
            )?;
            if value["status"].as_i64() != Some(200) {
                let info = value["info"].as_str().unwrap_or("酷狗歌词下载失败");
                return Err(info.to_string());
            }
            let content = value["content"].as_str().unwrap_or("");
            let decoded = base64::Engine::decode(
                &base64::engine::general_purpose::STANDARD,
                content,
            )
            .map_err(|_| "酷狗歌词内容不是有效的 base64".to_string())?;
            let text = String::from_utf8(decoded)
                .map_err(|_| "酷狗歌词内容不是有效的 UTF-8".to_string())?;
            Ok(json!({"kind": "lrc", "text": text}))
        }
        "QQ 音乐" => {
            let mid = request["token"].as_str().unwrap_or("").trim();
            if mid.is_empty()
                || mid.len() > 64
                || !mid.chars().all(|c| c.is_ascii_alphanumeric())
            {
                return Err("缺少 QQ 音乐歌曲标识，请重新搜索".into());
            }
            let payload = serde_json::json!({"req_1": {
                "module": "music.musichallSong.PlayLyricInfo",
                "method": "GetPlayLyricInfo",
                "param": {"songMID": mid, "songID": 0, "qrc": 0, "crypt": 0, "trans": 1, "ct": 24, "cv": 0},
            }});
            let value = qq_post(&client, payload)?;
            let data = &value["req_1"]["data"];
            let decode = |field: &str| -> Result<String, String> {
                use base64::Engine;
                let b64 = data[field].as_str().unwrap_or("");
                if b64.is_empty() {
                    return Ok(String::new());
                }
                let raw = base64::engine::general_purpose::STANDARD
                    .decode(b64.replace('\n', ""))
                    .map_err(|_| format!("QQ 音乐歌词 {field} 不是有效的 base64"))?;
                String::from_utf8(raw)
                    .map_err(|_| format!("QQ 音乐歌词 {field} 不是有效的 UTF-8"))
            };
            let text = decode("lyric")?;
            if text.is_empty() {
                return Err("该版本没有歌词".into());
            }
            let trans = decode("trans").unwrap_or_default();
            Ok(json!({"kind": "lrc", "text": text, "trans": trans}))
        }
        _ => Err("未知歌词来源".into()),
    }
}

use std::time::Duration;

#[cfg(test)]
mod tests {
    use super::{fnv1a64, qq_candidates, validate_url, with_transient_retry};
    use std::cell::Cell;

    #[test]
    fn fnv1a64_is_stable_and_matches_reference_vectors() {
        // RFC 8981 风格的公开测试向量："" 与 "a"
        assert_eq!(fnv1a64(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a64("a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a64("002LFlOM1Sv4WP"), fnv1a64("002LFlOM1Sv4WP"));
        assert_ne!(fnv1a64("003pE1GJ4Akkub"), fnv1a64("0005MLaW1TLg8c"));
    }

    #[test]
    fn qq_candidates_map_mid_to_token_and_numeric_id() {
        let value = serde_json::json!({"req_1": {"data": {"body": {"song": {"list": [
            {"mid": "002LFlOM1Sv4WP", "name": "情思", "interval": 331,
             "singer": [{"name": "湯幻月"}], "album": {"name": "情思"}},
            {"songmid": "0005MLaW1TLg8c", "songname": "相念", "interval": 259.0,
             "singer": [{"name": "阿YueYue"}], "albumname": "相念"},
            {"mid": "", "name": "无名条目", "interval": 1, "singer": []},
        ]}}}}});
        let rows = qq_candidates(&value);
        assert_eq!(rows.len(), 2, "空 mid 的条目应被丢弃");
        assert_eq!(rows[0]["provider"], "QQ 音乐");
        assert_eq!(rows[0]["token"], "002LFlOM1Sv4WP");
        assert_eq!(rows[0]["id"], fnv1a64("002LFlOM1Sv4WP"));
        assert_eq!(rows[0]["title"], "情思");
        assert_eq!(rows[0]["duration_ms"], 331000);
        assert_eq!(rows[1]["token"], "0005MLaW1TLg8c", "songmid 兼容字段也要支持");
        assert_eq!(rows[1]["duration_ms"], 259000);
    }

    #[test]
    fn transient_retry_recovers_once_and_reports_the_last_error() {
        // 第一次失败、第二次成功：返回成功
        let calls = Cell::new(0);
        let value = with_transient_retry(|| {
            let n = calls.get();
            calls.set(n + 1);
            if n == 0 { Err("503".into()) } else { Ok(n) }
        })
        .unwrap();
        assert_eq!(value, 1);
        // 一直失败：返回最后一次错误，且总调用数 = 1 + 重试次数
        let calls = Cell::new(0);
        let error = with_transient_retry(|| {
            let n = calls.get();
            calls.set(n + 1);
            Err::<u8, _>(format!("失败{n}"))
        })
        .unwrap_err();
        assert_eq!(calls.get(), 2);
        assert_eq!(error, "失败1");
    }

    #[test]
    fn url_validation_allows_public_endpoints_and_rejects_local_and_reserved() {
        for ok in [
            "https://krcs.kugou.com/search",
            "https://lyrics.kugou.com/download",
            "https://lrclib.net/api/search",
            "https://music.163.com/api/search/get/",
        ] {
            assert!(validate_url(ok).is_ok(), "{ok} 不应被拒绝");
        }
        for bad in [
            "ftp://krcs.kugou.com/search",
            "not a url",
            "https://localhost/search",
            "https://sub.localhost/search",
            "https://127.0.0.1/search",
            "https://10.0.0.1/search",
            "https://192.168.1.1/search",
            "https://172.16.0.1/search",
            "https://169.254.1.1/search",
            "https://0.0.0.0/search",
            "https://100.64.0.1/search",
            "https://240.0.0.1/search",
            "https://[::1]/search",
            "https://[fe80::1]/search",
            "https://[fc00::1]/search",
        ] {
            assert!(validate_url(bad).is_err(), "{bad} 应被拒绝");
        }
    }
}
