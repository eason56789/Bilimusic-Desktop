//! 网易云音乐 API 客户端核心(P1 移植自 Electron 端 `src/main/api/netease.ts`)。
//!
//! 本阶段只移植:
//! - cookie 状态(TS 24-30 的 setter/getter + TS 207-226 的默认指纹 cookie)
//! - 请求封装 `weapi_post` / `eapi_post` / `plain_get`(与 TS `request()` 的
//!   头/URL/体逐字段一致)
//! - `get_song_url`(EAPI `/song/enhance/player/url/v1`,TS 568-587)
//! - `search`(WEAPI `/search/get`,即 TS `neteaseSearch` 使用的接口;
//!   TS 注释说明桌面端 cloudsearch/get/web 会报 50000005 反爬,故用经典 search/get)
//!
//! 加密载荷使用手工构造的 JSON 字符串,键序与 TS `JSON.stringify`(插入序)一致。
//! cookie 为模块级全局状态(OnceLock,镜像 TS 的模块级变量),登录/人机验证等
//! 流程由后续阶段接入,通过 `set_cookies` 注入完整 cookie map。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::header::{
    HeaderMap, HeaderValue, ACCEPT, ACCEPT_LANGUAGE, CONTENT_TYPE, COOKIE, REFERER, USER_AGENT,
};
use serde_json::Value;

use rand::Rng;

use super::http::{self, HttpError, HttpResult};
use super::netease_crypto as crypto;

/// PC 网页 UA(TS netease.ts 常量 UA)。
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

/// 质量档位(与渲染层设置项顺序一致:`standard < higher < exhigh < lossless < hires`)。
pub const QUALITY_STANDARD: u32 = 0;
pub const QUALITY_HIGHER: u32 = 1;
pub const QUALITY_EXHIGH: u32 = 2;
pub const QUALITY_LOSSLESS: u32 = 3;
pub const QUALITY_HIRES: u32 = 4;

/// 搜索默认条数(TS `searchSongs` 的 limit 默认值)。
const SEARCH_LIMIT: u32 = 30;

// ============ cookie 状态(TS netease.ts 24-30 + 207-226) ============

/// 模块级 cookie 状态(name → value),镜像 TS `let cookies: Record<string, string>`。
static COOKIES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

fn cookie_lock() -> &'static Mutex<HashMap<String, String>> {
    COOKIES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 在 cookie 锁内执行 `f`;首次访问时种入默认反风控指纹 cookie。
fn with_cookies<T>(f: impl FnOnce(&mut HashMap<String, String>) -> T) -> T {
    let mut map = cookie_lock().lock().unwrap_or_else(|e| e.into_inner());
    if map.is_empty() {
        seed_fingerprint_cookies(&mut map);
    }
    f(&mut map)
}

/// TS `generateDeviceId()`:52 位大写十六进制设备 id。
fn generate_device_id() -> String {
    const HEX_UPPER: &[u8; 16] = b"0123456789ABCDEF";
    let mut rng = rand::thread_rng();
    (0..52)
        .map(|_| HEX_UPPER[rng.gen_range(0..16)] as char)
        .collect()
}

/// TS `randomHex32()`:16 字节 → 32 位 hex。
fn random_hex32() -> String {
    let mut rng = rand::thread_rng();
    let bytes: [u8; 16] = rng.gen();
    hex::encode(bytes)
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// TS `buildRiskCookies()`(207-226):完整反风控 cookie 指纹。
/// 字段集与 NeteaseCloudMusicApiEnhanced 的 processCookieObject 一致;
/// 本模块只在全局 cookie 为空时种入一次(deviceId 进程内保持不变)。
fn seed_fingerprint_cookies(map: &mut HashMap<String, String>) {
    let nuid = random_hex32();
    let now = now_millis();
    let mut rng = rand::thread_rng();
    let wn: String = (0..6).map(|_| (rng.gen_range(b'a'..=b'z')) as char).collect();
    let defaults = [
        ("os", "pc"),
        ("appver", "3.1.17.204416"),
        ("osver", "Microsoft-Windows-10-Professional-build-19045-64bit"),
        ("channel", "netease"),
    ];
    for (k, v) in defaults {
        map.insert(k.to_string(), v.to_string());
    }
    map.insert("deviceId".to_string(), generate_device_id());
    map.insert("_ntes_nuid".to_string(), nuid.clone());
    map.insert("_ntes_nnid".to_string(), format!("{nuid},{now}"));
    map.insert("WNMCID".to_string(), format!("{wn}.{now}.01.0"));
    map.insert("WEVNSM".to_string(), "1.0.0".to_string());
    map.insert("NMTID".to_string(), random_hex32());
}

/// TS `setNeteaseCookies(c)`:整体替换 cookie map;
/// 缺省时补 `os=pc` / `appver=8.10.35`(与 TS 一致)。
/// P3 登录后把解密出的完整用户 cookie map 喂进来即可。
pub fn set_cookies(c: HashMap<String, String>) {
    with_cookies(|map| {
        *map = c;
        map.entry("os".to_string())
            .or_insert_with(|| "pc".to_string());
        map.entry("appver".to_string())
            .or_insert_with(|| "8.10.35".to_string());
    });
}

/// TS `getNeteaseCookies()`:返回 cookie map 快照。
pub fn cookies() -> HashMap<String, String> {
    with_cookies(|map| map.clone())
}

/// TS `neteaseHasLogin()`。
pub fn has_login() -> bool {
    with_cookies(|map| {
        map.get("MUSIC_U")
            .map(|v| !v.is_empty())
            .unwrap_or(false)
    })
}

/// TS `cookieHeader()`:全部 cookie 拼成 Cookie 头值。
fn cookie_header() -> String {
    with_cookies(|map| {
        map.iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ")
    })
}

/// TS `mergeSetCookies(headers)`:把响应 Set-Cookie 合并进全局 cookie 状态。
fn merge_set_cookies(set_cookies: &[String]) {
    with_cookies(|map| {
        for sc in set_cookies {
            if let Some((name, value)) = http::parse_set_cookie(sc) {
                map.insert(name, value);
            }
        }
    });
}

// ============ 请求封装(TS `request()`,头/URL/体逐字段一致) ============

/// 公共请求头:UA / Referer / Accept / Accept-Language(TS request() 固定四项)。
fn base_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(UA));
    headers.insert(REFERER, HeaderValue::from_static("https://music.163.com"));
    headers.insert(ACCEPT, HeaderValue::from_static("*/*"));
    headers.insert(
        ACCEPT_LANGUAGE,
        HeaderValue::from_static("zh-CN,zh-Hans;q=0.9"),
    );
    headers
}

/// 按需附加 Cookie 头(TS:cookie 非空才写入)。
fn add_cookie_header(headers: &mut HeaderMap) -> HttpResult<()> {
    let cookie = cookie_header();
    if !cookie.is_empty() {
        let value = HeaderValue::from_str(&cookie)
            .map_err(|e| HttpError(format!("invalid cookie header: {e}")))?;
        headers.insert(COOKIE, value);
    }
    Ok(())
}

/// TS `callWeApi`:WEAPI POST `https://music.163.com/weapi{path}`,
/// query 带 `csrf_token`,体为 `params=<b64>&encSecKey=<hex>`。
async fn weapi_post(path: &str, payload_json: &str) -> HttpResult<Value> {
    let p = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
    let csrf = with_cookies(|map| map.get("__csrf").cloned().unwrap_or_default());
    let url = format!(
        "https://music.163.com/weapi{p}?csrf_token={}",
        http::form_urlencode(&csrf)
    );
    let (params, enc_sec_key) = crypto::weapi(payload_json, None);
    let mut headers = base_headers();
    add_cookie_header(&mut headers)?;
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/x-www-form-urlencoded"),
    );
    let body = format!(
        "params={}&encSecKey={}",
        http::form_urlencode(&params),
        http::form_urlencode(&enc_sec_key)
    );
    let resp = http::http_post_text(&url, body.as_bytes(), &headers).await?;
    merge_set_cookies(&resp.set_cookies);
    serde_json::from_str(&resp.text)
        .map_err(|e| HttpError(format!("JSON parse error: {e}; body: {}", http::head(&resp.text, 200))))
}

/// TS `callEApi`:EAPI POST `https://interface.music.163.com/eapi{path}`,
/// 体为 `params=<大写hex>`。
async fn eapi_post(path: &str, payload_json: &str) -> HttpResult<Value> {
    let p = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
    let url = format!("https://interface.music.163.com/eapi{p}");
    let params = crypto::eapi(&format!("/eapi{p}"), payload_json);
    let mut headers = base_headers();
    add_cookie_header(&mut headers)?;
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/x-www-form-urlencoded"),
    );
    let body = format!("params={}", http::form_urlencode(&params));
    let resp = http::http_post_text(&url, body.as_bytes(), &headers).await?;
    merge_set_cookies(&resp.set_cookies);
    serde_json::from_str(&resp.text)
        .map_err(|e| HttpError(format!("JSON parse error: {e}; body: {}", http::head(&resp.text, 200))))
}

/// TS `getApi`/plainGet:明文 GET(无加密参数),带公共头 + Cookie。
async fn plain_get(url: &str) -> HttpResult<Value> {
    let mut headers = base_headers();
    add_cookie_header(&mut headers)?;
    let resp = http::http_get_text(url, &headers).await?;
    merge_set_cookies(&resp.set_cookies);
    serde_json::from_str(&resp.text)
        .map_err(|e| HttpError(format!("JSON parse error: {e}; body: {}", http::head(&resp.text, 200))))
}

/// TS `ensureWeapiSession`:GET `https://music.163.com/` 预热会话
/// (响应是 HTML,不解析 JSON;失败忽略)。
async fn ensure_weapi_session() {
    let mut headers = base_headers();
    let _ = add_cookie_header(&mut headers);
    let _ = http::http_get_text("https://music.163.com/", &headers).await;
}

// ============ JSON 小工具 ============

/// JSON 字符串字面量(带引号;转义规则与 JSON.stringify 对 CJK 一样保持原样输出)。
fn json_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn code_of(json: &Value) -> Option<i64> {
    json.get("code").and_then(Value::as_i64)
}

/// 质量档位 → 网易云 `level` 参数(未知值回落到 exhigh,即 TS getSongUrl 默认)。
pub fn level_from_quality(quality: u32) -> &'static str {
    match quality {
        QUALITY_STANDARD => "standard",
        QUALITY_HIGHER => "higher",
        QUALITY_EXHIGH => "exhigh",
        QUALITY_LOSSLESS => "lossless",
        QUALITY_HIRES => "hires",
        _ => "exhigh",
    }
}

// ============ 歌曲播放地址(TS getSongUrl,568-587) ============

/// 获取播放地址(EAPI `/song/enhance/player/url/v1`)。返回原始 JSON 响应
/// (`code` + `data[0].url/type/level/freeTrialInfo` 等)。
///
/// `quality`:[`QUALITY_STANDARD`]..[`QUALITY_HIRES`](0=standard, 1=higher,
/// 2=exhigh, 3=lossless, 4=hires;未知值回落 exhigh,与 TS 默认 level 一致)。
pub async fn get_song_url(song_id: u64, quality: u32) -> HttpResult<Value> {
    let level = level_from_quality(quality);
    let payload = format!(
        "{{\"ids\":\"[{song_id}]\",\"level\":\"{level}\",\"encodeType\":\"flac\"}}"
    );
    let call = || eapi_post("/song/enhance/player/url/v1", &payload);
    let mut json = call().await?;
    // TS:code 301 且已登录时预热会话后重试一次
    if code_of(&json) == Some(301) && has_login() {
        ensure_weapi_session().await;
        json = call().await?;
    }
    Ok(json)
}

// ============ 搜索(TS neteaseSearch 使用的接口) ============

/// 歌曲搜索:WEAPI `/search/get`(type=1)。
///
/// 注意:桌面端 cloudsearch/get/web 会返回 50000005 反爬拦截(TS 注释),
/// 故沿用经典 search/get。返回原始 JSON(`result.songs/songCount/more`)。
/// limit 固定 30(TS `searchSongs` 默认值)。
pub async fn search(keyword: &str, offset: u32) -> HttpResult<Value> {
    let payload = format!(
        "{{\"s\":{},\"type\":\"1\",\"limit\":\"{}\",\"offset\":\"{offset}\"}}",
        json_quote(keyword),
        SEARCH_LIMIT
    );
    weapi_post("/search/get", &payload).await
}
