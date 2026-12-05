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

// ============ 明文 POST(TS callApi 的 'API' 模式,无加密) ============

/// TS `callApi`:明文 POST `https://music.163.com/api{path}`,体为
/// `URLSearchParams` 表单键值(不加密,默认带 Cookie)。仅本文件内部使用。
async fn api_post_form(path: &str, form: &[(&str, String)]) -> HttpResult<Value> {
    let p = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
    let url = format!("https://music.163.com/api{p}");
    let body = form
        .iter()
        .map(|(k, v)| format!("{k}={}", http::form_urlencode(v)))
        .collect::<Vec<_>>()
        .join("&");
    let mut headers = base_headers();
    add_cookie_header(&mut headers)?;
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/x-www-form-urlencoded"),
    );
    let resp = http::http_post_text(&url, body.as_bytes(), &headers).await?;
    merge_set_cookies(&resp.set_cookies);
    serde_json::from_str(&resp.text)
        .map_err(|e| HttpError(format!("JSON parse error: {e}; body: {}", http::head(&resp.text, 200))))
}

// ============ 歌曲明细(TS getSongDetail 589-598 / getSongDetailRaw 599-626) ============

/// 批量歌曲明细:WEAPI `/v3/song/detail`,载荷
/// `{"c":"[{\"id\":...},...]","ids":"[...]"}`(与 TS getSongDetail 一致;
/// getSongDetailRaw 是单 id 特例,`song_detail(&[id])` 同样覆盖)。
/// 返回原始 JSON(`songs` 数组:al/ar album publishTime pop fee 等全量字段,
/// `api:songDetail` 弹窗所需的 专辑/发行时间/人气/付费标记 都在里面)。
pub async fn song_detail(ids: &[u64]) -> HttpResult<Value> {
    let c: Vec<String> = ids.iter().map(|id| format!("{{\\\"id\\\":{id}}}")).collect();
    let ids_csv: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
    let payload = format!(
        "{{\"c\":\"[{}]\",\"ids\":\"[{}]\"}}",
        c.join(","),
        ids_csv.join(",")
    );
    weapi_post("/v3/song/detail", &payload).await
}

// ============ 歌单(TS getPlaylistDetail 670-674 / getPlaylistDetailWithMeta
// 675-696 / getPlaylistMeta 735-760) ============

/// 歌单曲目聚合单批条数(TS getPlaylistDetailWithMeta 的 batch = 500)。
const PLAYLIST_SONGS_BATCH: usize = 500;

/// 歌单全部曲目:明文 GET `/api/v6/playlist/detail?id={id}&n=100000&s=8`
/// 取 trackIds,再按 500/批 WEAPI `/v3/song/detail` 拉明细(TS 逐字段一致)。
/// 返回 TS-shaped 聚合对象 `{name, coverUrl, songs:[原始 v3 明文...]}`,
/// 即 TS getPlaylistDetailWithMeta 的形状(songs 不做 songFromNetease 映射,
/// 保留端点原始 JSON)。
pub async fn playlist_songs(playlist_id: u64) -> HttpResult<Value> {
    let url = format!(
        "https://music.163.com/api/v6/playlist/detail?id={playlist_id}&n=100000&s=8"
    );
    let json = plain_get(&url).await?;
    let name = json
        .pointer("/playlist/name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let cover_url = json
        .pointer("/playlist/coverImgUrl")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let track_ids: Vec<u64> = json
        .pointer("/playlist/trackIds")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|t| t.get("id").and_then(Value::as_u64))
                .collect()
        })
        .unwrap_or_default();
    let mut songs: Vec<Value> = Vec::with_capacity(track_ids.len());
    for batch in track_ids.chunks(PLAYLIST_SONGS_BATCH) {
        let part = song_detail(batch).await?;
        if let Some(arr) = part.get("songs").and_then(Value::as_array) {
            songs.extend(arr.iter().cloned());
        }
    }
    Ok(serde_json::json!({
        "name": name,
        "coverUrl": cover_url,
        "songs": songs,
    }))
}

/// 歌单元信息原始响应:明文 GET `/api/v6/playlist/detail?id={id}&n=10&s=8`
/// (TS getPlaylistMeta 的同一端点)。返回原始 JSON(`code` + `playlist`:
/// name/coverImgUrl/description/playCount/subscribedCount/shareCount/
/// commentCount/createTime/updateTime/creator.nickname/tags/trackCount),
/// TS 的 NeteasePlaylistMeta 扁平映射由调用方按需取字段。
pub async fn playlist_meta(playlist_id: u64) -> HttpResult<Value> {
    let url = format!("https://music.163.com/api/v6/playlist/detail?id={playlist_id}&n=10&s=8");
    plain_get(&url).await
}

// ============ 歌手(TS getArtistSongs 726-734 / getArtistDetail 761-787) ============

/// 歌手热门歌曲:WEAPI `/artist/top/song`,载荷
/// `{"id":"{id}","order":"hot","limit":"{limit}","offset":"{offset}"}`。
/// TS getArtistSongs 只传 `{id, order:'hot'}`(limit/offset 走服务端默认);
/// NCMA artist_top_song 模块的标准参数是 `{order, id, limit, offset}`,
/// Rust 签名按任务要求带 offset/limit(`limit=0` 回落 NCMA 默认 100)。
/// 返回原始 JSON(`songs` 数组)。
pub async fn artist_songs(artist_id: u64, offset: u32, limit: u32) -> HttpResult<Value> {
    let limit = if limit == 0 { 100 } else { limit };
    let payload = format!(
        "{{\"id\":\"{artist_id}\",\"order\":\"hot\",\"limit\":\"{limit}\",\"offset\":\"{offset}\"}}"
    );
    weapi_post("/artist/top/song", &payload).await
}

/// 歌手详情:WEAPI `/v1/artist/{id}`(载荷 `{}`,带 name/picUrl/briefDesc/
/// alias/musicSize/albumSize/mvSize) + WEAPI `/artist/follow/count/get`
/// 取粉丝数(与 TS 一致:失败不影响主流程)。成功时把 `fansCount` 注入
/// 返回 JSON 的 `artist` 对象。neteaseWiki.ts 复用同一资料(briefDesc 在
/// 原始响应里,无需重复请求)。返回原始 JSON(`code` + `artist`)。
pub async fn artist_detail(artist_id: u64) -> HttpResult<Value> {
    let mut json = weapi_post(&format!("/v1/artist/{artist_id}"), "{}").await?;
    if let Ok(fans) = weapi_post(
        "/artist/follow/count/get",
        &format!("{{\"id\":\"{artist_id}\"}}"),
    )
    .await
    {
        let n = fans
            .pointer("/data/fansCnt")
            .and_then(Value::as_i64)
            .filter(|n| *n >= 0);
        if let (Some(n), Some(artist)) = (n, json.get_mut("artist")) {
            if artist.is_object() {
                artist["fansCount"] = Value::from(n);
            }
        }
    }
    Ok(json)
}

// ============ 个性化推荐(TS getPersonalizedPlaylists 803-829) ============

/// 推荐歌单条数(TS 默认 12;IPC api:neteasePersonalized 也传 12)。
const PERSONALIZED_LIMIT: u32 = 12;

/// 网易云推荐歌单(主页展示,无需登录)。与 TS 一致:先试明文公开接口
/// `POST /api/personalized/playlist`(form: limit=12&total=true),结果为空
/// 或请求失败再回落 WEAPI `/personalized`(limit=12)。返回原始 JSON
/// (`code` + `result` 数组:id/name/picUrl/playCount/creator 等)。
pub async fn personalized() -> HttpResult<Value> {
    let plain = api_post_form(
        "/personalized/playlist",
        &[
            ("limit", PERSONALIZED_LIMIT.to_string()),
            ("total", "true".to_string()),
        ],
    )
    .await;
    if let Ok(json) = plain {
        let non_empty = json
            .pointer("/result")
            .and_then(Value::as_array)
            .map_or(false, |a| !a.is_empty());
        if non_empty {
            return Ok(json);
        }
    }
    weapi_post(
        "/personalized",
        &format!("{{\"limit\":\"{PERSONALIZED_LIMIT}\"}}"),
    )
    .await
}


/// 临时探针(诊断 suggest 用,随 suggest 修复一并删除)
pub async fn weapi_post_for_probe(path: &str, payload: &str) -> HttpResult<Value> {
    weapi_post(path, payload).await
}

// ============ Song 归一化(TS songFromNetease 492-510 + searchSongs 512-542) ============

/// TS `songFromNetease`:网易云 v3/搜索原始对象 → 应用统一 Song 形状。
/// fee=1 VIP / fee=4 数字专辑 / privilege.st<0 受限 → vipOnly。
pub fn song_from_netease(raw: &Value) -> Value {
    let fee = raw
        .get("fee")
        .and_then(Value::as_i64)
        .or_else(|| raw.pointer("/privilege/fee").and_then(Value::as_i64))
        .unwrap_or(0);
    let st = raw.pointer("/privilege/st").and_then(Value::as_i64);
    let blocked = matches!(st, Some(v) if v < 0);
    let ar = raw.get("ar").or_else(|| raw.get("artists"));
    let al = raw.get("al").or_else(|| raw.get("album"));
    let artist_names: Vec<String> = ar
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.get("name").and_then(Value::as_str))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let id = raw.get("id").and_then(Value::as_i64).unwrap_or(0);
    let duration_ms = raw
        .get("dt")
        .or_else(|| raw.get("duration"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let duration_secs = ((duration_ms as f64) / 1000.0).round() as i64;
    let added_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    serde_json::json!({
        "id": format!("netease-{id}"),
        "title": raw.get("name").and_then(Value::as_str).unwrap_or("未知"),
        "artist": if artist_names.is_empty() { "未知".to_string() } else { artist_names.join(" / ") },
        "album": al.and_then(|a| a.get("name")).and_then(Value::as_str).unwrap_or(""),
        "coverUrl": al.and_then(|a| a.get("picUrl")).and_then(Value::as_str),
        "duration": duration_secs,
        "source": "NETEASE",
        "page": 1,
        "neteaseId": id,
        "addedAt": added_at,
        "vipOnly": fee == 1 || fee == 4 || blocked,
    })
}

/// TS `searchSongs(keyword, limit=30, offset)`:
/// search/get → songFromNetease 归一化 → 旧接口缺封面时用 song_detail 批量补齐。
/// 返回 `{songs, hasMore, total}`(TS searchSongs 返回形状)。
pub async fn search_songs(keyword: &str, limit: u32, offset: u32) -> HttpResult<Value> {
    let payload = format!(
        "{{\"s\":{},\"type\":\"1\",\"limit\":\"{limit}\",\"offset\":\"{offset}\"}}",
        json_quote(keyword)
    );
    let json = weapi_post("/search/get", &payload).await?;
    let result = json.get("result").cloned().unwrap_or(Value::Null);
    let raw_songs = result.get("songs").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut songs: Vec<Value> = raw_songs.iter().map(song_from_netease).collect();
    // 旧版 search/get 不返回封面,用 song/detail 一次性补齐
    let need_cover = songs
        .iter()
        .any(|s| s.get("coverUrl").map(|c| c.is_null()).unwrap_or(true));
    if need_cover {
        let ids: Vec<u64> = songs
            .iter()
            .filter(|s| s.get("coverUrl").map(|c| c.is_null()).unwrap_or(true))
            .filter_map(|s| s.get("neteaseId").and_then(Value::as_u64))
            .collect();
        if !ids.is_empty() {
            if let Ok(details) = song_detail(&ids).await {
                use std::collections::HashMap;
                let mut cover_map: HashMap<u64, Option<String>> = HashMap::new();
                if let Some(list) = details.get("songs").and_then(Value::as_array) {
                    for d in list {
                        if let Some(id) = d.get("id").and_then(Value::as_u64) {
                            cover_map.insert(
                                id,
                                d.get("al")
                                    .or_else(|| d.get("album"))
                                    .and_then(|a| a.get("picUrl"))
                                    .and_then(Value::as_str)
                                    .map(str::to_owned),
                            );
                        }
                    }
                }
                for s in songs.iter_mut() {
                    let missing = s.get("coverUrl").map(|c| c.is_null()).unwrap_or(true);
                    if missing {
                        if let Some(id) = s.get("neteaseId").and_then(Value::as_u64) {
                            if let Some(Some(cover)) = cover_map.get(&id) {
                                s["coverUrl"] = Value::String(cover.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    let has_more = result.get("more").and_then(Value::as_bool).unwrap_or(false);
    let total = result
        .get("songCount")
        .and_then(Value::as_i64)
        .unwrap_or(songs.len() as i64);
    Ok(serde_json::json!({
        "songs": songs,
        "hasMore": has_more,
        "total": total,
    }))
}

/// TS `searchArtists`(netease.ts 697-705):歌手搜索,返回 `result.artists` 原始数组。
pub async fn search_artists(keyword: &str, limit: u32) -> HttpResult<Value> {
    let payload = format!(
        "{{\"s\":{},\"type\":\"100\",\"limit\":\"{limit}\",\"offset\":\"0\"}}",
        json_quote(keyword)
    );
    let json = weapi_post("/search/get", &payload).await?;
    Ok(json
        .pointer("/result/artists")
        .cloned()
        .unwrap_or(Value::Array(Vec::new())))
}

// ============ 官方搜索联想(TS searchSuggest 1023-1054) ============

/// TS `searchSuggest`:weapi search/suggest/keyword(limit 8)→ 热搜兜底。
/// 三段降级:1) suggest/keyword;2) 载荷带 csrf_token 变体;3) 热搜列表按包含关系过滤。
pub async fn search_suggest(keyword: &str) -> HttpResult<Value> {
    let kw = keyword.trim().to_string();
    let mut out: Vec<Value> = Vec::new();
    let mut push = |out: &mut Vec<Value>, v: &Value| {
        if let Some(s) = v.as_str() {
            let s = s.trim();
            if !s.is_empty() && !out.iter().any(|x| x.as_str() == Some(s)) {
                out.push(Value::String(s.to_string()));
            }
        }
    };
    // 解析 suggest 响应:orderMatch/usermatch/song/artists/albums/playlists/mvid 等段
    let parse = |out: &mut Vec<Value>, json: &Value| {
        if let Some(result) = json.get("result") {
            for key in ["orderMatch", "usermatch", "song", "artists", "albums", "playlists", "mvid"] {
                if let Some(list) = result.get(key).and_then(Value::as_array) {
                    for it in list {
                        // orderMatch 项是纯字符串,其余是对象
                        match it {
                            Value::String(_) => push(out, it),
                            _ => {
                                if let Some(name) = it.get("name").or_else(|| it.get("nickname")).and_then(Value::as_str) {
                                    push(out, &Value::String(name.to_string()));
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    let mut payload = format!(
        "{{\"keyword\":{},\"limit\":\"8\"}}",
        json_quote(&kw)
    );
    if cookies().get("__csrf").is_none() {
        // 预热会话(带默认指纹 cookie 的轻量请求)
        let _ = weapi_post("/search/get", "{\"s\":\" \",\"type\":\"1\",\"limit\":\"1\",\"offset\":\"0\"}").await;
    }
    let csrf = cookies().get("__csrf").cloned().unwrap_or_default();
    if !csrf.is_empty() {
        payload = format!(
            "{{\"keyword\":{},\"limit\":\"8\",\"csrf_token\":{}}}",
            json_quote(&kw),
            json_quote(&csrf)
        );
    }
    if let Ok(json) = weapi_post("/search/suggest/keyword", &payload).await {
        parse(&mut out, &json);
        if !out.is_empty() {
            return Ok(Value::Array(out.into_iter().take(8).collect()));
        }
    }
    // 变体:csrf 放载荷再试
    if let Ok(json) = weapi_post(
        "/search/suggest/keyword",
        &format!("{{\"keyword\":{},\"limit\":\"8\",\"csrf_token\":{}}}", json_quote(&kw), json_quote(&csrf)),
    )
    .await
    {
        parse(&mut out, &json);
        if !out.is_empty() {
            return Ok(Value::Array(out.into_iter().take(8).collect()));
        }
    }
    // 兜底:热搜列表按包含关系过滤
    if let Ok(hot) = weapi_post("/hotsearchlist/get", "{}").await {
        let mut words: Vec<String> = Vec::new();
        if let Some(list) = hot.pointer("/data").and_then(Value::as_array) {
            for it in list {
                if let Some(w) = it.get("searchWord").and_then(Value::as_str) {
                    words.push(w.to_string());
                }
            }
        }
        if words.is_empty() {
            if let Some(list) = hot.pointer("/result/hots").and_then(Value::as_array) {
                for it in list {
                    if let Some(w) = it.get("first").and_then(Value::as_str) {
                        words.push(w.to_string());
                    }
                }
            }
        }
        let kwl = kw.to_lowercase();
        for w in words {
            let wl = w.to_lowercase();
            if wl.contains(&kwl) || kwl.contains(&wl) {
                push(&mut out, &Value::String(w));
            }
        }
    }
    Ok(Value::Array(out.into_iter().take(8).collect()))
}

// ============ 歌曲评论(TS getMusicComments 901-932) ============

/// TS `getMusicComments`:公开接口 `api/v1/resource/comments/R_SO_4_{id}`(明文 GET)。
/// comments 恒为时间倒序(sortType 被服务端忽略);热度取响应内置 hotComments(仅首页)。
pub async fn get_music_comments(song_id: u64, offset: u32, limit: u32, order: &str) -> HttpResult<Value> {
    let url = format!(
        "https://music.163.com/api/v1/resource/comments/R_SO_4_{song_id}?limit={limit}&offset={offset}"
    );
    let json = plain_get(&url).await?;
    let map = |c: &Value| {
        serde_json::json!({
            "id": c.get("commentId").cloned().unwrap_or(Value::Null),
            "user": c.pointer("/user/nickname").and_then(Value::as_str).unwrap_or("未知"),
            "avatar": c.pointer("/user/avatarUrl").and_then(Value::as_str).unwrap_or(""),
            "content": c.get("content").and_then(Value::as_str).unwrap_or(""),
            "time": c.get("time").and_then(Value::as_i64).unwrap_or(0),
            "likedCount": c.get("likedCount").and_then(Value::as_i64).unwrap_or(0),
        })
    };
    if order == "hot" {
        if offset > 0 {
            return Ok(serde_json::json!({ "total": 0, "comments": [], "hasMore": false }));
        }
        let hot: Vec<Value> = json
            .get("hotComments")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(&map).collect())
            .unwrap_or_default();
        return Ok(serde_json::json!({ "total": hot.len(), "comments": hot, "hasMore": false }));
    }
    let comments: Vec<Value> = json
        .get("comments")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(&map).collect())
        .unwrap_or_default();
    let has_more = json.get("more").and_then(Value::as_bool).unwrap_or(false);
    let total = json.get("total").and_then(Value::as_i64).unwrap_or(0);
    Ok(serde_json::json!({ "total": total, "comments": comments, "hasMore": has_more }))
}
