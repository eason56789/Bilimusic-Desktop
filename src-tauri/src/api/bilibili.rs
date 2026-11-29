//! Bilibili API 客户端 P1 播放核心(精确移植 `src/main/api/bilibili.ts` 的
//! cookie 状态 / wbi 搜索 / 播放地址解析部分)。
//!
//! 未移植(P2/P3):charts、QR 登录、评论、观看上报等。
//! 与 TS 的差异:TS `fetch` 对非 2xx 仍解析响应体,而共用 HTTP 层 `http::http_get_text`
//! 对非 2xx 直接报错——B 站这些接口正常路径都是 200 + JSON code,行为一致。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use reqwest::header::{HeaderMap, HeaderValue, COOKIE, ORIGIN, REFERER, USER_AGENT};
use serde_json::{json, Value};

use super::http::{self, HttpError, HttpResult};
use super::wbi;

// ============ cookie 状态(TS bilibili.ts 14-51) ============

/// 用户 cookie(登录后设置);TS `export let biliCookie` 的模块态。
static BILI_COOKIE: OnceLock<Mutex<String>> = OnceLock::new();
/// TS `deviceCookieReady`:cookie 变更后需重新补齐设备字段。
static DEVICE_COOKIE_READY: OnceLock<Mutex<bool>> = OnceLock::new();

fn bili_cookie_cell() -> &'static Mutex<String> {
    BILI_COOKIE.get_or_init(|| Mutex::new(String::new()))
}

fn device_ready_cell() -> &'static Mutex<bool> {
    DEVICE_COOKIE_READY.get_or_init(|| Mutex::new(false))
}

/// TS setBiliCookie:整体替换 cookie;设备字段需重新补齐。
/// (TS 的 cookieSaver 持久化回调由 ipc 层接 store,Rust 侧接线时再挂。)
pub fn set_cookie(c: &str) {
    *bili_cookie_cell().lock().unwrap_or_else(|e| e.into_inner()) = c.to_string();
    *device_ready_cell().lock().unwrap_or_else(|e| e.into_inner()) = false;
}

pub fn get_cookie() -> String {
    bili_cookie_cell()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// TS collectSetCookie(bilibili.ts 690-697):每条 Set-Cookie 取 `;` 前第一段,
/// 含 `=` 的拼成 `"a=1; b=2"`。
pub fn collect_set_cookie(set_cookies: &[String]) -> String {
    set_cookies
        .iter()
        .map(|c| c.split(';').next().unwrap_or("").to_string())
        .filter(|c| c.contains('='))
        .collect::<Vec<_>>()
        .join("; ")
}

/// TS mergeCookieStrings(bilibili.ts 699-708):按名字合并,后者覆盖,
/// 保持首次出现的顺序(TS Map 语义)。
pub fn merge_cookie_strings(a: &str, b: &str) -> String {
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, String> = HashMap::new();
    for part in a.split(';').chain(b.split(';')) {
        let t = part.trim();
        if !t.contains('=') {
            continue;
        }
        let idx = t.find('=').expect("contains '=' was checked");
        let key = t[..idx].to_string();
        let value = t[idx + 1..].to_string();
        if !map.contains_key(&key) {
            order.push(key.clone());
        }
        map.insert(key, value);
    }
    order
        .iter()
        .map(|k| format!("{}={}", k, map[k]))
        .collect::<Vec<_>>()
        .join("; ")
}

/// TS ensureBiliDeviceCookies(bilibili.ts 35-51):登录轮询只收集账号 cookie,
/// 缺设备字段(buvid3/buvid4/b_nut 等)的请求会被网页接口风控。
/// 访问主站抓 Set-Cookie 合并进 biliCookie,进程内只做一次;失败复位标记下次重试。
pub async fn ensure_device_cookie() {
    let already_ready = {
        let mut ready = device_ready_cell().lock().unwrap_or_else(|e| e.into_inner());
        if *ready {
            true
        } else {
            *ready = true;
            false
        }
    };
    if already_ready {
        return;
    }
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(http::DEFAULT_USER_AGENT));
    headers.insert(REFERER, HeaderValue::from_static("https://www.bilibili.com/"));
    match http::http_get_text("https://www.bilibili.com/", &headers).await {
        Ok(resp) => {
            let collected = collect_set_cookie(&resp.set_cookies);
            if !collected.is_empty() {
                let mut current = bili_cookie_cell()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                *current = merge_cookie_strings(&current, &collected);
            }
        }
        Err(e) => {
            eprintln!("[Bilibili] device cookie fetch failed, will retry: {e}");
            *device_ready_cell().lock().unwrap_or_else(|e| e.into_inner()) = false;
        }
    }
}

// ============ 请求助手(TS baseHeaders / getJson / wbiGetJson) ============

/// TS baseHeaders(bilibili.ts 53-61):UA/Referer/Origin,extra 覆盖同名头。
fn base_headers(extra: Option<&HeaderMap>) -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(USER_AGENT, HeaderValue::from_static(http::DEFAULT_USER_AGENT));
    h.insert(REFERER, HeaderValue::from_static("https://www.bilibili.com/"));
    h.insert(ORIGIN, HeaderValue::from_static("https://www.bilibili.com"));
    if let Some(extra) = extra {
        for (k, v) in extra.iter() {
            h.insert(k.clone(), v.clone());
        }
    }
    h
}

/// TS getJson(bilibili.ts 63-75):补设备 cookie → 带 cookie 的 GET → JSON 解析,
/// 解析失败报 `B站响应解析失败 HTTP <status>`。
async fn get_json(url: &str, extra: Option<&HeaderMap>) -> HttpResult<Value> {
    ensure_device_cookie().await;
    let mut headers = base_headers(extra);
    let cookie = get_cookie();
    if !cookie.is_empty() && !headers.contains_key(COOKIE) {
        if let Ok(value) = HeaderValue::from_str(&cookie) {
            headers.insert(COOKIE, value);
        }
    }
    let resp = http::http_get_text(url, &headers).await?;
    serde_json::from_str(&resp.text)
        .map_err(|_| HttpError(format!("B站响应解析失败 HTTP {}", resp.status)))
}

/// TS wbiGetJson(bilibili.ts 81-94):签名 → GET;仅当服务端判定签名失效
/// (-403/-352)时强制刷新密钥并重试一次。
pub async fn wbi_get(
    build_url: impl Fn(&[(String, String)]) -> String,
    params: &[(String, String)],
    extra: Option<&HeaderMap>,
) -> HttpResult<Value> {
    let signed = wbi::wbi_sign(params).await?;
    let mut json = get_json(&build_url(&signed.pairs), extra).await?;
    let code = json.get("code").and_then(Value::as_i64).unwrap_or(0);
    if code == -403 || code == -352 {
        wbi::refresh_wbi_key().await?;
        let retry = wbi::wbi_sign(params).await?;
        json = get_json(&build_url(&retry.pairs), extra).await?;
    }
    Ok(json)
}

// ============ 搜索(TS searchVideos 129-167) ============

/// wbi 签名搜索,返回完整 JSON(调用方自行取 `data.result`)。
pub async fn search(keyword: &str, page: u32, order: &str) -> HttpResult<Value> {
    let params: Vec<(String, String)> = vec![
        ("search_type".to_string(), "video".to_string()),
        ("keyword".to_string(), keyword.to_string()),
        ("page".to_string(), page.to_string()),
        ("page_size".to_string(), "20".to_string()),
        ("platform".to_string(), "pc".to_string()),
        ("web_location".to_string(), "1430654".to_string()),
        ("order".to_string(), order.to_string()),
    ];
    let mut extra = HeaderMap::new();
    let referer = format!(
        "https://search.bilibili.com/video?keyword={}",
        wbi::ts_encode_component(keyword)
    );
    extra.insert(REFERER, HeaderValue::from_str(&referer).unwrap_or(HeaderValue::from_static("https://search.bilibili.com")));
    extra.insert(ORIGIN, HeaderValue::from_static("https://search.bilibili.com"));
    wbi_get(
        |q| {
            format!(
                "https://api.bilibili.com/x/web-interface/wbi/search/type?{}",
                wbi::build_query(q)
            )
        },
        &params,
        Some(&extra),
    )
    .await
}

// ============ 视频信息 / 分P(TS getVideoPages 199-219,cid 查找路径) ============

#[derive(Debug, Clone)]
pub struct BiliPage {
    pub cid: i64,
    pub page: i64,
    pub part: String,
    pub duration: i64,
}

/// 分P 列表(code != 0 或 data 非数组时返回空)。
pub async fn get_video_pages(bvid: &str) -> HttpResult<Vec<BiliPage>> {
    let json = get_json(
        &format!("https://api.bilibili.com/x/player/pagelist?bvid={bvid}"),
        None,
    )
    .await?;
    let is_ok = json.get("code").and_then(Value::as_i64) == Some(0)
        && json.get("data").is_some_and(Value::is_array);
    if !is_ok {
        return Ok(Vec::new());
    }
    Ok(json["data"]
        .as_array()
        .expect("is_array was checked")
        .iter()
        .map(|p| BiliPage {
            cid: p.get("cid").and_then(Value::as_i64).unwrap_or(0),
            page: p.get("page").and_then(Value::as_i64).unwrap_or(0),
            part: p.get("part").and_then(Value::as_str).unwrap_or("").to_string(),
            duration: p.get("duration").and_then(Value::as_i64).unwrap_or(0),
        })
        .collect())
}

/// 第 page 页的 cid(越界回退第 1 页,无则 0)。
pub async fn get_cid_for_page(bvid: &str, page: u32) -> HttpResult<i64> {
    let pages = get_video_pages(bvid).await?;
    let idx = if page >= 1 { (page as usize) - 1 } else { 0 };
    Ok(pages
        .get(idx)
        .or_else(|| pages.first())
        .map(|p| p.cid)
        .unwrap_or(0))
}

// ============ 播放地址(TS 259-394) ============

/// TS DashAudio(bilibili.ts 261-266)。
#[derive(Debug, Clone, PartialEq)]
pub struct DashAudio {
    pub id: i64,
    pub base_url: String,
    pub bandwidth: i64,
    pub size: i64,
}

/// TS AUDIO_ID_PRIORITY(bilibili.ts 292):dash.audio 取优顺序
/// 30280(320k) > 30232(132k) > 30216(64k)。
pub const AUDIO_ID_PRIORITY: [i64; 3] = [30280, 30232, 30216];

/// TS dashAudioQuality(bilibili.ts 269-284):quality id → 描述。
pub fn dash_audio_quality(id: i64) -> String {
    match id {
        30251 => "Hi-Res 无损".to_string(),
        30250 => "杜比全景声".to_string(),
        30280 => "320k".to_string(),
        30232 => "132k".to_string(),
        30216 => "64k".to_string(),
        _ => id.to_string(),
    }
}

/// TS pickBestDashAudio(bilibili.ts 295-311)纯函数移植:
/// 过滤有 `baseUrl`/`base_url` 的项,按 (优先级升序, bandwidth 降序) 稳定排序取首。
/// 为什么不能直接取第一条:接口返回顺序没有任何保证,曾出现低码率排在首位的情况;
/// 同一档位再按 bandwidth 降序兜一层。
pub fn pick_best_dash_audio(audios: &[Value]) -> Option<DashAudio> {
    let usable: Vec<&Value> = audios
        .iter()
        .filter(|a| {
            let has = |key: &str| {
                a.get(key)
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty())
            };
            has("baseUrl") || has("base_url")
        })
        .collect();
    if usable.is_empty() {
        return None;
    }
    // TS rank:在 AUDIO_ID_PRIORITY 中的下标,不在表内(含 id 缺失)排到最后
    let mut sorted: Vec<&Value> = usable;
    sorted.sort_by_key(|a| {
        let id = a.get("id").and_then(Value::as_i64);
        let rank = id
            .and_then(|id| AUDIO_ID_PRIORITY.iter().position(|&x| x == id))
            .unwrap_or(AUDIO_ID_PRIORITY.len());
        // TS `?? 0`:bandwidth 缺失/非数值按 0;键取负实现降序(stable sort 保原序)
        let bandwidth = a.get("bandwidth").and_then(Value::as_i64).unwrap_or(0);
        (rank, -bandwidth)
    });
    let best = sorted[0];
    Some(DashAudio {
        id: best.get("id").and_then(Value::as_i64).unwrap_or(0),
        base_url: best
            .get("baseUrl")
            .and_then(Value::as_str)
            .or_else(|| best.get("base_url").and_then(Value::as_str))
            .unwrap_or("")
            .to_string(),
        bandwidth: best.get("bandwidth").and_then(Value::as_i64).unwrap_or(0),
        size: best.get("size").and_then(Value::as_i64).unwrap_or(0),
    })
}

/// TS fetchPlayUrl 的返回(bilibili.ts 355):dash 取优结果或 durl(整段 MP4)。
struct PlayUrlParts {
    dash_audio: Option<DashAudio>,
    durl: Option<String>,
}

/// TS fetchPlayUrl(bilibili.ts 351-373):wbi 签名的 playurl;失败返回 None 并继续兜底链。
async fn fetch_play_url(bvid: &str, cid: i64, fnval: &str) -> Option<PlayUrlParts> {
    let params: Vec<(String, String)> = vec![
        ("bvid".to_string(), bvid.to_string()),
        ("cid".to_string(), cid.to_string()),
        ("qn".to_string(), "80".to_string()),
        ("fnval".to_string(), fnval.to_string()),
        ("fourk".to_string(), "1".to_string()),
        ("fnver".to_string(), "0".to_string()),
    ];
    let mut extra = HeaderMap::new();
    let referer = format!("https://www.bilibili.com/video/{bvid}");
    extra.insert(
        REFERER,
        HeaderValue::from_str(&referer).unwrap_or(HeaderValue::from_static("https://www.bilibili.com/")),
    );
    let json = match wbi_get(
        |q| {
            format!(
                "https://api.bilibili.com/x/player/wbi/playurl?{}",
                wbi::build_query(q)
            )
        },
        &params,
        Some(&extra),
    )
    .await
    {
        Ok(json) => json,
        Err(e) => {
            eprintln!("[Bilibili] playurl error {e}");
            return None;
        }
    };
    if json.get("code").and_then(Value::as_i64) != Some(0)
        || json.get("data").is_none_or(Value::is_null)
    {
        return None;
    }
    let data = &json["data"];
    let dash_audio = data
        .get("dash")
        .and_then(|d| d.get("audio"))
        .and_then(Value::as_array)
        .and_then(|audios| pick_best_dash_audio(audios));
    let durl = data
        .get("durl")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter().find_map(|d| {
                d.get("url")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
            })
        });
    Some(PlayUrlParts { dash_audio, durl })
}

/// TS fetchHtml5Url(bilibili.ts 375-394):非 wbi 的 html5 整段 MP4 兜底
/// (不走 getJson:无 cookie 头、不触发设备 cookie 补齐)。
async fn fetch_html5_url(bvid: &str, cid: i64) -> Option<String> {
    let qs: Vec<(String, String)> = vec![
        ("bvid".to_string(), bvid.to_string()),
        ("cid".to_string(), cid.to_string()),
        ("qn".to_string(), "64".to_string()),
        ("fnval".to_string(), "0".to_string()),
        ("platform".to_string(), "html5".to_string()),
        ("high_quality".to_string(), "1".to_string()),
    ];
    // TS URLSearchParams(空格→+);实际取值(bvid/cid/常量)不含空格,与 %20 编码等价
    let query = qs
        .iter()
        .map(|(k, v)| {
            format!(
                "{}={}",
                http::form_urlencode(k),
                http::form_urlencode(v)
            )
        })
        .collect::<Vec<_>>()
        .join("&");
    let mut extra = HeaderMap::new();
    extra.insert(
        REFERER,
        HeaderValue::from_str(&format!("https://www.bilibili.com/video/{bvid}"))
            .unwrap_or(HeaderValue::from_static("https://www.bilibili.com/")),
    );
    let headers = base_headers(Some(&extra));
    let url = format!("https://api.bilibili.com/x/player/playurl?{query}");
    let resp = http::http_get_text(&url, &headers).await.ok()?;
    let json: Value = serde_json::from_str(&resp.text).ok()?;
    if json.get("code").and_then(Value::as_i64) != Some(0) || json.get("data").is_none() {
        return None;
    }
    json["data"]
        .get("durl")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter().find_map(|d| {
                d.get("url")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
            })
        })
}

/// TS resolvePlayUrl(bilibili.ts 323-349):fnval 80 → 16 → html5 兜底链。
///
/// `has_video` 是唯一可信的容器判据:`durl`(老接口 / html5 兜底)拿到的是整段 MP4
/// (视频轨+音频轨),只有 dash 音频才是纯音频。返回 JSON:
/// `{ url, fragmented, quality, quality_id?, has_video, bvid, cid }`。
/// `cid` 传 None 时走分P查找路径(取第 1 页 cid,见 TS getCidForPage)。
pub async fn resolve_play_url(bvid: &str, cid: Option<i64>, prefer_html5: bool) -> HttpResult<Value> {
    let cid = match cid {
        Some(cid) => cid,
        None => get_cid_for_page(bvid, 1).await?,
    };
    let decision = |url: &str, fragmented: bool, quality: &str, quality_id: Option<i64>, has_video: bool| {
        let mut obj = json!({
            "url": url,
            "fragmented": fragmented,
            "quality": quality,
            "has_video": has_video,
            "bvid": bvid,
            "cid": cid,
        });
        if let Some(qid) = quality_id {
            obj["quality_id"] = json!(qid);
        }
        obj
    };
    // html5 完整 mp4(兼容性最好,但体积最大:带视频轨)
    if prefer_html5 {
        if let Some(url) = fetch_html5_url(bvid, cid).await {
            return Ok(decision(&url, false, "标准 128k", None, true));
        }
    }
    // DASH 纯音频 fnval=80 → 16 → html5 兜底
    for fnval in ["80", "16"] {
        let Some(parts) = fetch_play_url(bvid, cid, fnval).await else {
            continue;
        };
        if let Some(audio) = &parts.dash_audio {
            return Ok(decision(
                &audio.base_url,
                true,
                &dash_audio_quality(audio.id),
                Some(audio.id),
                false,
            ));
        }
        // 没有 dash 音频却给了 durl:这是整段 MP4,必须让上层知道它有视频轨
        if let Some(durl) = &parts.durl {
            return Ok(decision(durl, false, "标准", None, true));
        }
    }
    if let Some(url) = fetch_html5_url(bvid, cid).await {
        return Ok(decision(&url, false, "标准 128k", None, true));
    }
    Err(HttpError(format!("无法获取播放地址 {bvid} (cid {cid})")))
}
