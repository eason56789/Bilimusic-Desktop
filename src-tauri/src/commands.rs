//! BiliMusic Tauri 2 桥接命令层(P0 脚手架)。
//!
//! 命令命名:`.w/tauri-contract.md` 中 139 个 Electron channel 一一对应为 snake_case 命令
//! (如 `api:biliSearch` → `api_bili_search`),由渲染层 `tinvoke(cmd, positional)` 统一调用。
//!
//! 参数约定:所有命令统一接收 `args: serde_json::Value`,恒为**位置参数数组**(对应
//! ipcRenderer.invoke 的第 2..n 个参数,按原顺序);需要 `AppHandle` 的命令由 Tauri 注入,
//! 渲染层仍只传 `{ args: positional }`。未取到的参数在实现阶段按需 `serde_json::from_value` 解析。
//!
//! P0 行为:除标注"P0 实装"的 12 个命令外,其余一律返回
//! `Err("P0 stub: <原 Electron channel> 未实现")`,不 panic(消息保留原 channel 名便于 grep)。
//!
//! 安全红线:绝不写 library.json;不创建托盘/悬浮窗/登录窗;不发任何网络请求。

use tauri::Manager;
use serde_json::Value;

/// P0 未实装命令的统一桩:返回 Err,消息使用原 Electron channel 名,便于与渲染层日志对齐。
fn stub(channel: &str) -> Result<serde_json::Value, String> {
    Err(format!("P0 stub: {} 未实现", channel))
}

/// 获取主窗口(tauri.conf.json 中 label 为 "main" 的窗口)。
fn main_window(app: &tauri::AppHandle) -> Result<tauri::WebviewWindow, String> {
    app.get_webview_window("main")
        .ok_or_else(|| "main 窗口未找到".to_string())
}


// ============================== api (34 个) ==============================

/// api:artistDetail(platform, id) → ok(UnifiedArtistDetail)(ipc.ts:493)
#[tauri::command]
pub async fn api_artist_detail(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let platform = arr.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
    let id = arr
        .get(1)
        .and_then(|v| v.as_str().map(str::to_owned).or_else(|| v.as_u64().map(|n| n.to_string())))
        .unwrap_or_default();
    match crate::api::artist::artist_detail(&platform, &id).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// api:artistSongs(platform, id) → ok(Song[])(ipc.ts:502)
#[tauri::command]
pub async fn api_artist_songs(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let platform = arr.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
    let id = arr
        .get(1)
        .and_then(|v| v.as_str().map(str::to_owned).or_else(|| v.as_u64().map(|n| n.to_string())))
        .unwrap_or_default();
    match crate::api::artist::artist_songs(&platform, &id).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// api:biliSearch(keyword, page, order) → ok(Song[])(ipc.ts:442 原样)
#[tauri::command]
pub async fn api_bili_search(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let kw = arr.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
    let page = arr.get(1).and_then(|v| v.as_u64()).unwrap_or(1) as u32;
    let order = arr.get(2).and_then(|v| v.as_str()).unwrap_or("totalrank").to_string();
    match crate::api::bilibili::search_videos(&kw, page, &order).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// api:biliSuggest(keyword) → string[](ipc.ts:445 原样)
#[tauri::command]
pub async fn api_bili_suggest(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let kw = arr.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
    match crate::api::bilibili::fetch_suggestions(&kw).await {
        Ok(list) => Ok(list),
        Err(_) => Ok(serde_json::Value::Array(Vec::new())),
    }
}

/// api:chartCatalog(platform) → ok(ChartCatalog)
#[tauri::command]
pub async fn api_chart_catalog(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let platform = arr.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
    match crate::api::charts::chart_catalog(&platform).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// api:chartSongs(platform, chartId) → ok(ChartDetail)
#[tauri::command]
pub async fn api_chart_songs(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let platform = arr.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
    let chart_id = arr.get(1).and_then(|v| v.as_str()).unwrap_or("").to_string();
    match crate::api::charts::chart_songs(&platform, &chart_id).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// TODO(P2 后续):B站评论(bilibili 评论客户端移植后接)、跨平台 findNeteaseMatch。
#[tauri::command]
pub async fn api_comments(args: serde_json::Value) -> Result<serde_json::Value, String> {
    use crate::api::{netease, qq_comments};
    let arr = args.as_array().cloned().unwrap_or_default();
    let song = arr.first().cloned().unwrap_or(Value::Null);
    let offset = arr.get(1).and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let order = arr
        .get(2)
        .and_then(|v| v.as_str())
        .unwrap_or("hot")
        .to_string();
    let platform = arr.get(3).and_then(|v| v.as_str()).map(str::to_owned);
    let aggregate = arr.get(4).and_then(|v| v.as_bool()).unwrap_or(false);

    let ok_r = |data: Value| Ok(serde_json::json!({ "ok": true, "data": data }));
    let err_r = |msg: &str| Ok(serde_json::json!({ "ok": false, "error": msg }));

    let fetch_netease = || async {
        let Some(id) = song.get("neteaseId").and_then(|v| v.as_u64()).filter(|v| *v != 0) else {
            return err_r("网易云未找到对应歌曲");
        };
        match netease::get_music_comments(id, offset, 20, &order).await {
            Ok(r) => ok_r(r),
            Err(e) => err_r(&e.0),
        }
    };
    let fetch_qq = || async {
        // TS: song.qqId(数字 id 字符串)优先;仅 mid 时 H 的 qq_comments 内部解析数字 id
        let qid = song
            .get("qqId")
            .and_then(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .or_else(|| v.as_i64().map(|n| n.to_string()))
            })
            .filter(|s| !s.is_empty())
            .or_else(|| {
                song.get("qqMid")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            });
        let Some(qid) = qid else {
            return err_r("网易云未找到对应歌曲");
        };
        match qq_comments::qq_comments(&qid, offset, 20, &order).await {
            Ok(r) => ok_r(r),
            Err(e) => err_r(&e.0),
        }
    };

    // B站评论(视频级;非B站歌按「歌名 歌手」搜视频兜底)
    let fetch_bili = || async {
        use crate::api::bilibili;
        let bvid = song
            .get("bvid")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let bvid = match bvid {
            Some(b) => b,
            None => {
                // 非B站歌曲:搜一个同名视频,取其评论区
                let title = song.get("title").and_then(|v| v.as_str()).unwrap_or("");
                let artist = song.get("artist").and_then(|v| v.as_str()).unwrap_or("");
                match bilibili::search_videos(&format!("{title} {artist}"), 1, "totalrank").await {
                    Ok(list) => {
                        let hit = list
                            .as_array()
                            .and_then(|a| a.first())
                            .and_then(|it| it.get("bvid"))
                            .and_then(|v| v.as_str())
                            .map(str::to_owned);
                        match hit {
                            Some(b) => b,
                            None => return err_r("B站未找到同名视频"),
                        }
                    }
                    Err(_) => return err_r("B站评论获取失败"),
                }
            }
        };
        match bilibili::get_video_comments(&bvid, offset as i64, &order).await {
            Ok(r) => ok_r(r),
            Err(_) => err_r("B站评论获取失败"),
        }
    };

    // 聚合模式:并发拉取可用平台,合并混排(TS 810-843;B站评论待后续)
    if aggregate {
        let mut jobs: Vec<(&str, std::pin::Pin<Box<dyn std::future::Future<Output = Result<serde_json::Value, String>> + Send>>)> =
            Vec::new();
        if song.get("bvid").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false) {
            jobs.push(("bilibili", Box::pin(fetch_bili())));
        }
        jobs.push(("netease", Box::pin(fetch_netease())));
        jobs.push(("qq", Box::pin(fetch_qq())));
        let mut valid: Vec<(String, Value)> = Vec::new();
        for (p, run) in jobs {
            if let Ok(serde_json::Value::Object(map)) = run.await {
                let ok_flag = map.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                let data = map.get("data").cloned().unwrap_or(Value::Null);
                let n = data
                    .get("comments")
                    .and_then(|c| c.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                if ok_flag && n > 0 {
                    valid.push((p.to_string(), data));
                }
            }
        }
        if valid.is_empty() {
            return err_r("各平台均未找到评论区");
        }
        let mut merged: Vec<Value> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (p, data) in &valid {
            if let Some(list) = data.get("comments").and_then(|c| c.as_array()) {
                for c in list {
                    let content = c.get("content").and_then(|v| v.as_str()).unwrap_or("");
                    if content.trim().is_empty() {
                        continue;
                    }
                    let user = c.get("user").and_then(|v| v.as_str()).unwrap_or("");
                    let key = format!("{}:{}:{}", p, user, content.chars().take(60).collect::<String>());
                    if seen.contains(&key) {
                        continue;
                    }
                    seen.insert(key);
                    let mut item = c.clone();
                    item["platform"] = Value::String(p.clone());
                    merged.push(item);
                }
            }
        }
        let hot_order = order == "hot";
        merged.sort_by(|a, b| {
            let key = |v: &Value| {
                if hot_order {
                    v.get("likes").and_then(Value::as_i64).unwrap_or(0)
                } else {
                    v.get("time").and_then(Value::as_i64).unwrap_or(0)
                }
            };
            key(b).cmp(&key(a))
        });
        let per_page = 30i64;
        let total = merged.len() as i64;
        let start = (offset as i64).max(0) as usize;
        let end = (((offset as i64) + per_page).max(0) as usize).min(merged.len());
        let page_comments = &merged[start.min(merged.len())..end];
        return ok_r(serde_json::json!({
            "total": total,
            "hasMore": (offset as i64) + per_page < total,
            "comments": page_comments,
        }));
    }

    // 显式指定平台
    match platform.as_deref() {
        Some("qq") => return fetch_qq().await,
        Some("netease") => return fetch_netease().await,
        Some("bilibili") => return fetch_bili().await,
        _ => {}
    }
    // 默认:原曲平台优先(TS 845-856)
    let source = song.get("source").and_then(Value::as_str).unwrap_or("");
    if source == "QQMUSIC" || song.get("qqMid").and_then(Value::as_str).map(|s| !s.is_empty()).unwrap_or(false) {
        return fetch_qq().await;
    }
    if source == "KUGOU" {
        let ne = fetch_netease().await?;
        let ne_ok = ne.get("ok").and_then(Value::as_bool).unwrap_or(false);
        if ne_ok {
            return Ok(ne);
        }
        return fetch_qq().await;
    }
    if song.get("neteaseId").and_then(Value::as_u64).unwrap_or(0) != 0 {
        return fetch_netease().await;
    }
    if song.get("bvid").and_then(Value::as_str).map(|s| !s.is_empty()).unwrap_or(false) {
        return fetch_bili().await;
    }
    err_r("该来源暂不支持评论(可在播放后查看B站评论)")
}

/// P0 实装(原通道 `api:desktopSources`):返回桌面采集源占位列表。
#[tauri::command]
pub fn api_desktop_sources(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    Ok(serde_json::json!([
        { "id": "loopback", "name": "系统声音" }
    ]))
}

/// api:findArtist(name) → ok(跨平台歌手结果)(ipc.ts:483)
#[tauri::command]
pub async fn api_find_artist(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let name = arr.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
    match crate::api::artist::find_artist(&name).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// 原通道 `api:getRecognizeToken`(P0 桩)。
#[tauri::command]
pub fn api_get_recognize_token(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("api:getRecognizeToken")
}

/// api:kugouArtistSongs(artistId) → ok(Song[])。TS getKugouArtistSongs(artistId, 1, 50)。
#[tauri::command]
pub async fn api_kugou_artist_songs(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let sid = arr.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
    match crate::api::kugou_search::kugou_artist_songs(&sid, 1).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// api:kugouSearch(keyword, page) → ok(Song[])。TS kugou.searchKugouSongs(keyword, page, 30)。
#[tauri::command]
pub async fn api_kugou_search(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let kw = arr.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
    let page = arr.get(1).and_then(|v| v.as_u64()).unwrap_or(1) as u32;
    match crate::api::kugou_search::kugou_search(&kw, page, 30).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// 原通道 `api:kugouSearchArtists`(P0 桩)。
#[tauri::command]
pub fn api_kugou_search_artists(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("api:kugouSearchArtists")
}

/// 原通道 `api:kugouSearchPlaylists`(P0 桩)。
#[tauri::command]
pub fn api_kugou_search_playlists(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("api:kugouSearchPlaylists")
}

/// 原通道 `api:neteaseArtistDetail`。位置参数:args[0]=artistId(number)。
#[tauri::command]
pub async fn api_netease_artist_detail(
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let id = arr
        .first()
        .and_then(|v| v.as_u64())
        .ok_or("api:neteaseArtistDetail 缺 artistId")?;
    match crate::api::netease::artist_detail(id).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// 原通道 `api:neteaseArtistSongs`。位置参数:args[0]=artistId。
#[tauri::command]
pub async fn api_netease_artist_songs(
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let id = arr
        .first()
        .and_then(|v| v.as_u64())
        .ok_or("api:neteaseArtistSongs 缺 artistId")?;
    match crate::api::netease::artist_songs(id, 0, 0).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// 原通道 `api:neteaseFindArtist`(P0 桩;跨平台匹配引擎 P2 后续接入)。
#[tauri::command]
pub fn api_netease_find_artist(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("api:neteaseFindArtist")
}

/// 原通道 `api:neteasePersonalized`。
#[tauri::command]
pub async fn api_netease_personalized(
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let _ = args;
    match crate::api::netease::personalized().await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// 原通道 `api:neteasePlaylistMeta`。位置参数:args[0]=playlistId。
#[tauri::command]
pub async fn api_netease_playlist_meta(
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let id = arr
        .first()
        .and_then(|v| v.as_u64())
        .ok_or("api:neteasePlaylistMeta 缺 id")?;
    match crate::api::netease::playlist_meta(id).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// 原通道 `api:neteasePlaylistSongs`。位置参数:args[0]=playlistId。
#[tauri::command]
pub async fn api_netease_playlist_songs(
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let id = arr
        .first()
        .and_then(|v| v.as_u64())
        .ok_or("api:neteasePlaylistSongs 缺 id")?;
    match crate::api::netease::playlist_songs(id).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// 原通道 `api:neteaseSearch`。位置参数:args[0]=keyword,args[1]=offset(可缺省)。
/// 返回 ApiResponse({ok,data:{songs,hasMore,total}}),与 ipc.ts:446-452 一致。
#[tauri::command]
pub async fn api_netease_search(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let kw = arr
        .first()
        .and_then(|v| v.as_str())
        .ok_or("api:neteaseSearch 缺 keyword")?
        .to_string();
    let offset = arr.get(1).and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    match crate::api::netease::search_songs(&kw, 30, offset).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// 原通道 `api:neteaseSearchArtists`(P0 桩)。
#[tauri::command]
pub fn api_netease_search_artists(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("api:neteaseSearchArtists")
}

/// 原通道 `api:neteaseSearchPlaylists`(P0 桩)。
#[tauri::command]
pub fn api_netease_search_playlists(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("api:neteaseSearchPlaylists")
}

/// api:qqArtistSongs(artistId) → ok(Song[])。TS getQqArtistSongs(artistId, 1, 50)。
#[tauri::command]
pub async fn api_qq_artist_songs(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let mid = arr.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
    match crate::api::qq_search::qq_artist_songs(&mid, 1).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// api:qqSearch(keyword, page) → ok(Song[])。TS qqmusic.searchQqSongs(keyword, page, 30)。
#[tauri::command]
pub async fn api_qq_search(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let kw = arr.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
    let page = arr.get(1).and_then(|v| v.as_u64()).unwrap_or(1) as u32;
    match crate::api::qq_search::qq_search(&kw, page).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// api:qqSearchArtists(keyword, page) → ok(SourceArtistBrief[])。
#[tauri::command]
pub async fn api_qq_search_artists(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let kw = arr.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
    let page = arr.get(1).and_then(|v| v.as_u64()).unwrap_or(1) as u32;
    match crate::api::qq_search::qq_search_artists(&kw, page).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// api:qqSearchPlaylists(keyword, page) → ok(SourcePlaylistBrief[])。
#[tauri::command]
pub async fn api_qq_search_playlists(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let kw = arr.first().and_then(|v| v.as_str()).unwrap_or("").to_string();
    let page = arr.get(1).and_then(|v| v.as_u64()).unwrap_or(1) as u32;
    match crate::api::qq_search::qq_search_playlists(&kw, page).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// 原通道 `api:recognizeAudio`(P0 桩)。
#[tauri::command]
pub fn api_recognize_audio(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("api:recognizeAudio")
}

/// 原通道 `api:setRecognizeToken`(P0 桩)。
#[tauri::command]
pub fn api_set_recognize_token(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("api:setRecognizeToken")
}

/// api:songClimax(song) → HighlightPoint[] | null(不包 ApiResponse,ipc.ts:671 原样)。
#[tauri::command]
pub async fn api_song_climax(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let song = arr.first().cloned().unwrap_or(serde_json::Value::Null);
    let hash = song
        .get("kugouHash")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            let id = song.get("id").and_then(|v| v.as_str()).unwrap_or("");
            if id.starts_with("kg-") {
                Some(id[3..].to_string())
            } else {
                None
            }
        });
    match hash {
        Some(h) => match crate::api::kugou_search::kugou_climax(&h).await {
            Ok(points) => Ok(Value::Array(points)),
            Err(_) => Ok(Value::Null),
        },
        None => Ok(Value::Null),
    }
}

/// 原通道 `api:songDetail`(P0 桩)。
#[tauri::command]
pub fn api_song_detail(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("api:songDetail")
}

/// api:songHot(song) → ok({items, errors})(ipc.ts:681 ok 包装)
#[tauri::command]
pub async fn api_song_hot(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let song = arr.first().cloned().unwrap_or(serde_json::Value::Null);
    match crate::api::song_hot::song_hot(&song).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// api:songWiki(song) → ok(NeteaseSongWiki)(ipc.ts:746 ok 包装)
#[tauri::command]
pub async fn api_song_wiki(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let song = arr.first().cloned().unwrap_or(serde_json::Value::Null);
    match crate::api::wiki::get_song_wiki(&song).await {
        Ok(data) => Ok(serde_json::json!({ "ok": true, "data": data })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e.0 })),
    }
}

/// 原通道 `api:sourcePlaylistSongs`(P0 桩)。
#[tauri::command]
pub fn api_source_playlist_songs(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("api:sourcePlaylistSongs")
}


// ============================== app (13 个) ==============================

/// 原通道 `app:backupCreate`(P0 桩)。
#[tauri::command]
pub fn app_backup_create(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("app:backupCreate")
}

/// app:checkUpdate() → UpdateCheckResult(GitHub Releases 语义比较)
#[tauri::command]
pub async fn app_check_update(args: Value) -> Result<Value, String> {
    let _ = args;
    match crate::update::check_update().await {
        Ok(result) => Ok(result),
        Err(e) => Ok(serde_json::json!({
            "status": "error",
            "error": e
        })),
    }
}

/// app:clearCache() → 清理的字节数
#[tauri::command]
pub async fn app_clear_cache(app: tauri::AppHandle, args: Value) -> Result<Value, String> {
    use tauri::Manager;
    let _ = args;
    let dir = app
        .path()
        .app_data_dir()
        .map(|d| d.join("cache"))
        .map_err(|e| e.to_string())?;
    let mut freed: u64 = 0;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let p = e.path();
            let size = if p.is_file() {
                e.metadata().map(|m| m.len()).unwrap_or(0)
            } else {
                0
            };
            if p.is_file() {
                if std::fs::remove_file(&p).is_ok() {
                    freed += size;
                }
            } else if p.is_dir() {
                let s = dir_size(&p);
                if std::fs::remove_dir_all(&p).is_ok() {
                    freed += s;
                }
            }
        }
    }
    // 音频缓存也清(media::cache)
    let n = crate::media::cache::clear_cache().await;
    let _ = n;
    Ok(serde_json::json!(freed))
}

/// P0 实装(原通道 `app:copy`):no-op 返回 true(剪贴板 P4 再接)。
#[tauri::command]
pub fn app_copy(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    Ok(serde_json::json!(true))
}

/// app:factoryReset() → true(恢复出厂:清库 + 清缓存)
#[tauri::command]
pub fn app_factory_reset(app: tauri::AppHandle, args: Value) -> Result<Value, String> {
    use tauri::Manager;
    let _ = args;
    if let Ok(dir) = app.path().app_data_dir() {
        let lib = dir.join("library.json");
        let _ = std::fs::remove_file(&lib);
        let _ = std::fs::remove_file(dir.join("library.json.tmp"));
    }
    // 重置内存库
    crate::store::mutate(|root| {
        *root = crate::store::empty_data();
    });
    crate::store::save_now();
    Ok(Value::Bool(true))
}

/// app:openCacheDir() → true
#[tauri::command]
pub fn app_open_cache_dir(app: tauri::AppHandle, args: Value) -> Result<Value, String> {
    use tauri::Manager;
    let _ = args;
    let dir = app
        .path()
        .app_data_dir()
        .map(|d| d.join("cache"))
        .map_err(|e| e.to_string())?;
    let _ = std::fs::create_dir_all(&dir);
    let _ = open_path(&dir.to_string_lossy());
    Ok(Value::Bool(true))
}

/// P0 实装(原通道 `app:openExternal`):仅允许 http/https,用 `cmd /C start "" <url>` 打开。
#[tauri::command]
pub fn app_open_external(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let url = args
        .get(0)
        .and_then(|v| v.as_str())
        .ok_or_else(|| "app:openExternal 需要 url 参数".to_string())?;
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(format!("app:openExternal 仅允许 http/https URL: {}", url));
    }
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    Ok(serde_json::json!(true))
}

/// app:pickLocalAudio() → string[](多选本地音频)
#[tauri::command]
pub async fn app_pick_local_audio(
    app: tauri::AppHandle,
    args: Value,
) -> Result<Value, String> {
    use tauri_plugin_dialog::DialogExt;
    let _ = args;
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .set_title("选择本地音频")
        .add_filter(
            "音频",
            &["mp3", "flac", "m4a", "wav", "ogg", "aac", "opus", "m4s"],
        )
        .pick_files(move |paths| {
            let _ = tx.send(paths);
        });
    let picked = tokio::task::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| e.to_string())?;
    let files: Vec<Value> = picked
        .unwrap_or_default()
        .into_iter()
        .map(|p| Value::String(p.to_string()))
        .collect();
    Ok(Value::Array(files))
}

/// app:pickLyricFile() → {path, content} | null
#[tauri::command]
pub async fn app_pick_lyric_file(
    app: tauri::AppHandle,
    args: Value,
) -> Result<Value, String> {
    use tauri_plugin_dialog::DialogExt;
    let _ = args;
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .set_title("选择歌词文件")
        .add_filter("歌词", &["lrc", "txt", "yrc", "qrc"])
        .pick_file(move |p| {
            let _ = tx.send(p);
        });
    let picked = tokio::task::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| e.to_string())?;
    match picked {
        Some(p) => {
            let path = p.to_string();
            let content = std::fs::read_to_string(&path).unwrap_or_default();
            Ok(serde_json::json!({ "path": path, "content": content }))
        }
        None => Ok(Value::Null),
    }
}

/// app:relaunch() → true(重启应用)
#[tauri::command]
pub fn app_relaunch(app: tauri::AppHandle, args: Value) -> Result<Value, String> {
    let _ = args;
    crate::commands::flush_store();
    app.restart();
}

/// 原通道 `app:restoreBackup`(P0 桩)。
#[tauri::command]
pub fn app_restore_backup(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("app:restoreBackup")
}

/// P0 实装(原通道 `app:setWindowEffect`):no-op 返回 true(窗口材质 vibrancy P4 再接)。
#[tauri::command]
pub fn app_set_window_effect(
    app: tauri::AppHandle,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    use tauri::Manager;
    let arr = args.as_array().cloned().unwrap_or_default();
    let effect = arr.first().and_then(|v| v.as_str()).unwrap_or("acrylic");
    let Some(win) = app.get_webview_window("main") else {
        return Ok(serde_json::json!(false));
    };
    apply_window_effect(&win, effect);
    Ok(serde_json::json!(true))
}

/// 应用窗口背景材质(Electron backgroundMaterial 的等价实现):
/// none = 纯色底;mica = Win11 云母;acrylic(默认) = 亚克力。
#[cfg(target_os = "windows")]
pub fn apply_window_effect(win: &tauri::WebviewWindow, effect: &str) {
    use window_vibrancy::{apply_acrylic, apply_mica};
    // 切换前先清掉上一次的材质
    let _ = window_vibrancy::clear_acrylic(win);
    let _ = window_vibrancy::clear_mica(win);
    match effect {
        "none" => {}
        "mica" => {
            if apply_mica(win, None).is_err() {
                let _ = apply_acrylic(win, Some((20, 20, 20, 125)));
            }
        }
        _ => {
            if apply_acrylic(win, Some((20, 20, 20, 125))).is_err() {
                let _ = apply_mica(win, None);
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn apply_window_effect(_win: &tauri::WebviewWindow, _effect: &str) {}

/// P0 实装(原通道 `app:version`):版本信息。electron 字段名保留以兼容渲染层,值改 tauri。
#[tauri::command]
pub fn app_version(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    Ok(serde_json::json!({
        "version": "2.0.0-alpha.0",
        "electron": "tauri",
        "platform": "windows"
    }))
}


// ============================== audio (1 个) ==============================

/// 原通道 `audio:prepare`。位置参数:args[0]=Song, args[1]=html5Fallback(bool,可缺省)。
/// 实际编排见 media::prepare(NETEASE/LOCAL 已实装;BILIBILI 等分支随 P1 后续接入)。
#[tauri::command]
pub async fn audio_prepare(
    app: tauri::AppHandle,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let arr = args
        .as_array()
        .cloned()
        .unwrap_or_else(|| Vec::new());
    let song = arr.first().cloned().unwrap_or(serde_json::Value::Null);
    let html5_fallback = arr.get(1).and_then(|v| v.as_bool()).unwrap_or(false);
    crate::media::prepare_audio_ipc(&app, song, html5_fallback).await
}


// ============================== auth (15 个) ==============================

/// 原通道 `auth:biliCookieLogin`(P0 桩)。
#[tauri::command]
pub fn auth_bili_cookie_login(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:biliCookieLogin")
}

/// 原通道 `auth:biliLogout`(P0 桩)。
#[tauri::command]
pub fn auth_bili_logout(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:biliLogout")
}

/// 原通道 `auth:biliQRStart`(P0 桩)。
#[tauri::command]
pub fn auth_bili_qrstart(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:biliQRStart")
}

/// 原通道 `auth:biliQRPoll`(P0 桩)。
#[tauri::command]
pub fn auth_bili_qrpoll(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:biliQRPoll")
}

/// 原通道 `auth:biliWebLogin`(P0 桩)。
#[tauri::command]
pub fn auth_bili_web_login(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:biliWebLogin")
}

/// 原通道 `auth:kgLogout`(P0 桩)。
#[tauri::command]
pub fn auth_kg_logout(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:kgLogout")
}

/// 原通道 `auth:kgQRPoll`(P0 桩)。
#[tauri::command]
pub fn auth_kg_qrpoll(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:kgQRPoll")
}

/// 原通道 `auth:kgQRStart`(P0 桩)。
#[tauri::command]
pub fn auth_kg_qrstart(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:kgQRStart")
}

/// 原通道 `auth:neCaptcha`(P0 桩)。
#[tauri::command]
pub fn auth_ne_captcha(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:neCaptcha")
}

/// 原通道 `auth:neLoginCaptcha`(P0 桩)。
#[tauri::command]
pub fn auth_ne_login_captcha(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:neLoginCaptcha")
}

/// 原通道 `auth:neLoginPassword`(P0 桩)。
#[tauri::command]
pub fn auth_ne_login_password(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:neLoginPassword")
}

/// 原通道 `auth:neLogout`(P0 桩)。
#[tauri::command]
pub fn auth_ne_logout(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:neLogout")
}

/// 原通道 `auth:neQRStart`(P0 桩)。
#[tauri::command]
pub fn auth_ne_qrstart(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:neQRStart")
}

/// 原通道 `auth:neQRPoll`(P0 桩)。
#[tauri::command]
pub fn auth_ne_qrpoll(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:neQRPoll")
}

/// 原通道 `auth:neWebLogin`(P0 桩)。
#[tauri::command]
pub fn auth_ne_web_login(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:neWebLogin")
}

/// 原通道 `auth:qqLogout`(P0 桩)。
#[tauri::command]
pub fn auth_qq_logout(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:qqLogout")
}

/// 原通道 `auth:qqWebLogin`(P0 桩)。
#[tauri::command]
pub fn auth_qq_web_login(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("auth:qqWebLogin")
}


// ============================== bili (5 个) ==============================

/// 原通道 `bili:favPage`(P0 桩)。
#[tauri::command]
pub fn bili_fav_page(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("bili:favPage")
}

/// 原通道 `bili:favFolders`(P0 桩)。
#[tauri::command]
pub fn bili_fav_folders(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("bili:favFolders")
}

/// 原通道 `bili:historyPage`(P0 桩)。
#[tauri::command]
pub fn bili_history_page(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("bili:historyPage")
}

/// 原通道 `bili:importFav`(P0 桩)。
#[tauri::command]
pub fn bili_import_fav(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("bili:importFav")
}

/// 原通道 `bili:importHistory`(P0 桩)。
#[tauri::command]
pub fn bili_import_history(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("bili:importHistory")
}

/// 原通道 `bili:reportWatch`(P0 桩)。
#[tauri::command]
pub fn bili_report_watch(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("bili:reportWatch")
}


// ============================== disguise (3 个) ==============================

/// 原通道 `disguise:create`(P0 桩)。
#[tauri::command]
pub fn disguise_create(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("disguise:create")
}

/// 原通道 `disguise:icon`(P0 桩)。
#[tauri::command]
pub fn disguise_icon(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("disguise:icon")
}

/// 原通道 `disguise:presets`(P0 桩)。
#[tauri::command]
pub fn disguise_presets(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("disguise:presets")
}


// ============================== download (7 个) ==============================

/// download:add(songs) → true
#[tauri::command]
pub fn download_add(app: tauri::AppHandle, args: serde_json::Value) -> Result<Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let songs = arr
        .first()
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    crate::downloads::enqueue(app, &songs);
    Ok(Value::Bool(true))
}

/// download:cancel(id) → true
#[tauri::command]
pub fn download_cancel(args: serde_json::Value) -> Result<Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    if let Some(id) = arr.first().and_then(Value::as_str) {
        crate::downloads::cancel(id);
    }
    Ok(Value::Bool(true))
}

/// download:chooseDir() → string|null(目录选择对话框)
#[tauri::command]
pub async fn download_choose_dir(
    app: tauri::AppHandle,
    args: serde_json::Value,
) -> Result<Value, String> {
    use tauri_plugin_dialog::DialogExt;
    let _ = args;
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .set_title("选择下载目录")
        .pick_folder(move |p| {
            let _ = tx.send(p);
        });
    // 对话框回调在 UI 线程;此处异步等待,不阻塞命令线程
    let picked = tokio::task::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|e| e.to_string())?;
    match picked {
        Some(p) => {
            let path = p.to_string();
            crate::store::set_setting("downloadDir", &Value::String(path.clone()));
            Ok(Value::String(path))
        }
        None => Ok(Value::Null),
    }
}

/// download:clear(failedOnly?) → true
#[tauri::command]
pub fn download_clear(args: serde_json::Value) -> Result<Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let failed_only = arr.first().and_then(Value::as_bool).unwrap_or(false);
    crate::downloads::clear(failed_only);
    Ok(Value::Bool(true))
}

/// download:openDir() → true(目录不存在先建)
#[tauri::command]
pub fn download_open_dir(app: tauri::AppHandle, args: serde_json::Value) -> Result<Value, String> {
    let _ = args;
    let s = crate::store::get_settings();
    let dir = s
        .get("downloadDir")
        .and_then(Value::as_str)
        .filter(|d| !d.is_empty())
        .map(str::to_owned);
    let target = match dir {
        Some(d) => d,
        None => {
            use tauri::Manager;
            app.path()
                .audio_dir()
                .map(|p| p.join("BiliMusic").to_string_lossy().to_string())
                .unwrap_or_default()
        }
    };
    if target.is_empty() {
        return Ok(Value::Bool(false));
    }
    let _ = std::fs::create_dir_all(&target);
    let _ = open_path(&target);
    Ok(Value::Bool(true))
}

/// download:openFile(recordId) → true(在资源管理器中定位)
#[tauri::command]
pub fn download_open_file(args: serde_json::Value) -> Result<Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let id = arr.first().and_then(|v| v.as_str()).unwrap_or("");
    let lib = crate::store::get_library();
    let path = lib
        .get("downloads")
        .and_then(Value::as_array)
        .and_then(|a| a.iter().find(|d| d.get("id").and_then(Value::as_str) == Some(id)))
        .and_then(|d| d.get("filePath"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    if let Some(p) = path {
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("explorer").arg(format!("/select,{p}")).spawn();
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = std::process::Command::new("xdg-open")
                .arg(std::path::Path::new(&p).parent().unwrap_or(std::path::Path::new("/")))
                .spawn();
        }
    }
    Ok(Value::Bool(true))
}

/// download:removeRecord(id) → true
#[tauri::command]
pub fn download_remove_record(args: serde_json::Value) -> Result<Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    if let Some(id) = arr.first().and_then(Value::as_str) {
        crate::downloads::remove_record(id);
    }
    Ok(Value::Bool(true))
}


// ============================== float (11 个) ==============================

/// float:control(cmd)(send 型):悬浮窗 → 主窗转发控制指令
#[tauri::command]
pub fn float_control(app: tauri::AppHandle, args: serde_json::Value) -> Result<Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    if let Some(cmd) = arr.first() {
        crate::float::forward_control(&app, cmd);
    }
    Ok(Value::Bool(true))
}

/// float:fitWidth(needed|null)(send 型):歌词过长临时加宽
#[tauri::command]
pub fn float_fit_width(app: tauri::AppHandle, args: serde_json::Value) -> Result<Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let needed = arr.first().and_then(Value::as_i64);
    crate::float::fit_width(&app, needed);
    Ok(Value::Bool(true))
}

/// float:menuClose()(send 型)
#[tauri::command]
pub fn float_menu_close(app: tauri::AppHandle, args: serde_json::Value) -> Result<Value, String> {
    let _ = args;
    crate::float::menu_close();
    Ok(Value::Bool(true))
}

/// float:menuGet() → FloatMenuState
#[tauri::command]
pub fn float_menu_get(app: tauri::AppHandle, args: serde_json::Value) -> Result<Value, String> {
    let _ = args;
    Ok(crate::float::menu_state(&app))
}

/// float:menuOpen()(send 型)
#[tauri::command]
pub fn float_menu_open(app: tauri::AppHandle, args: serde_json::Value) -> Result<Value, String> {
    let _ = args;
    crate::float::menu_open(&app);
    Ok(Value::Bool(true))
}

/// float:menuSet(key, value)(send 型):菜单改设置 → 主窗落盘
#[tauri::command]
pub fn float_menu_set(app: tauri::AppHandle, args: serde_json::Value) -> Result<Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let Some(key) = arr.first().and_then(|v| v.as_str()) else {
        return Ok(Value::Bool(false));
    };
    let value = arr.get(1).cloned().unwrap_or(Value::Null);
    crate::float::forward_menu_set(&app, &serde_json::json!({ "key": key, "value": value }));
    Ok(Value::Bool(true))
}

/// float:openMain() → 唤回主窗口
#[tauri::command]
pub fn float_open_main(app: tauri::AppHandle, args: serde_json::Value) -> Result<Value, String> {
    let _ = args;
    crate::float::open_main(&app);
    Ok(Value::Bool(true))
}

/// float:resetBounds() → 恢复默认位置/尺寸
#[tauri::command]
pub fn float_reset_bounds(app: tauri::AppHandle, args: serde_json::Value) -> Result<Value, String> {
    let _ = args;
    crate::float::reset_bounds(&app);
    Ok(Value::Bool(true))
}

/// float:setBounds(b)(send 型):用户拖动/缩放后落盘
#[tauri::command]
pub fn float_set_bounds(app: tauri::AppHandle, args: serde_json::Value) -> Result<Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    if let Some(b) = arr.first() {
        crate::float::apply_bounds(&app, b);
    }
    Ok(Value::Bool(true))
}

/// float:show(show) → bool
#[tauri::command]
pub async fn float_show(app: tauri::AppHandle, args: serde_json::Value) -> Result<Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let show = arr.first().and_then(Value::as_bool).unwrap_or(true);
    if show {
        crate::float::create_async(&app).await?;
        Ok(Value::Bool(true))
    } else {
        Ok(Value::Bool(crate::float::show(&app, false)))
    }
}

/// float:state(state)(send 型):主窗 → 悬浮窗转发歌词状态
#[tauri::command]
pub fn float_state(app: tauri::AppHandle, args: serde_json::Value) -> Result<Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    if let Some(state) = arr.first() {
        crate::float::forward_state(&app, state);
    }
    Ok(Value::Bool(true))
}


// ============================== kugou (2 个) ==============================

/// 原通道 `kugou:importPlaylist`(P0 桩)。
#[tauri::command]
pub fn kugou_import_playlist(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("kugou:importPlaylist")
}

/// 原通道 `kugou:userPlaylists`(P0 桩)。
#[tauri::command]
pub fn kugou_user_playlists(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("kugou:userPlaylists")
}


// ============================== library (20 个) ==============================

/// library:addListenTime(ms)
#[tauri::command]
pub fn library_add_listen_time(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let ms = arr.first().and_then(|v| v.as_f64()).unwrap_or(0.0);
    crate::store::add_listen_time(ms);
    Ok(Value::Bool(true))
}

/// library:addRecent(song)
#[tauri::command]
pub fn library_add_recent(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    if let Some(song) = arr.first() {
        crate::store::add_recent(song);
    }
    Ok(Value::Bool(true))
}

/// library:addSearchHistory(q)
#[tauri::command]
pub fn library_add_search_history(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    if let Some(q) = arr.first().and_then(|v| v.as_str()) {
        crate::store::add_search_history(q);
    }
    Ok(Value::Bool(true))
}

/// library:addSong(song)
#[tauri::command]
pub fn library_add_song(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    if let Some(song) = arr.first() {
        crate::store::add_song(song);
    }
    Ok(Value::Bool(true))
}

/// library:addToPlaylist(playlistId, songs) → Playlist[]
#[tauri::command]
pub fn library_add_to_playlist(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let pid = arr.first().and_then(|v| v.as_str()).unwrap_or("");
    let songs = arr
        .get(1)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(crate::store::add_to_playlist(pid, &songs))
}

/// library:clearRecent()
#[tauri::command]
pub fn library_clear_recent(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    crate::store::clear_recent();
    Ok(Value::Bool(true))
}

/// library:clearSearchHistory()
#[tauri::command]
pub fn library_clear_search_history(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    crate::store::clear_search_history();
    Ok(Value::Bool(true))
}

/// library:createPlaylist(name, description) → Playlist
#[tauri::command]
pub fn library_create_playlist(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let name = arr.first().and_then(|v| v.as_str()).unwrap_or("");
    let desc = arr.get(1).and_then(|v| v.as_str());
    Ok(crate::store::create_playlist(name, desc))
}

/// library:dedupeFavorites() → 按「标题+歌手」归并(保留收藏顺序靠前者)
#[tauri::command]
pub fn library_dedupe_favorites(
    app: tauri::AppHandle,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let _ = (app, args);
    let favs = crate::store::get_favorites();
    let empty: Vec<Value> = Vec::new();
    let list = favs.as_array().unwrap_or(&empty);
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut kept: Vec<String> = Vec::new();
    for s in list {
        let title = s.get("title").and_then(Value::as_str).unwrap_or("").trim();
        let artist = s.get("artist").and_then(Value::as_str).unwrap_or("").trim();
        let key = format!("{}|{}", title, artist);
        if seen.contains(&key) {
            continue;
        }
        seen.insert(key);
        if let Some(id) = s.get("id").and_then(Value::as_str) {
            kept.push(id.to_string());
        }
    }
    crate::store::mutate(|root| {
        if let Some(r) = root.as_object_mut() {
            r.insert(
                "favoriteIds".to_string(),
                Value::Array(kept.iter().map(|s| Value::String(s.clone())).collect()),
            );
        }
    });
    Ok(crate::store::get_favorites())
}

/// library:deletePlaylist(id)
#[tauri::command]
pub fn library_delete_playlist(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    if let Some(id) = arr.first().and_then(|v| v.as_str()) {
        crate::store::delete_playlist(id);
    }
    Ok(Value::Bool(true))
}

/// P0 实装(原通道 `library:get`):只读 app_data_dir/library.json;缺失时返回契约约定的
/// library:get → 全量库快照
#[tauri::command]
pub fn library_get(
    app: tauri::AppHandle,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let _ = (app, args);
    Ok(crate::store::get_library())
}

/// 原通道 `library:getFavorites`(只读):favoriteIds 顺序映射到 songs,缺失跳过。
/// library:getFavorites() → Song[]
#[tauri::command]
pub fn library_get_favorites(
    app: tauri::AppHandle,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let _ = (app, args);
    Ok(crate::store::get_favorites())
}

/// 原通道 `library:importSourcePlaylist`(P0 桩)。
#[tauri::command]
pub fn library_import_source_playlist(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("library:importSourcePlaylist")
}

/// library:removeFromPlaylist(playlistId, songId) → Playlist[]
#[tauri::command]
pub fn library_remove_from_playlist(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let pid = arr.first().and_then(|v| v.as_str()).unwrap_or("");
    let sid = arr.get(1).and_then(|v| v.as_str()).unwrap_or("");
    Ok(crate::store::remove_from_playlist(pid, sid))
}

/// library:removeSearchHistory(q)
#[tauri::command]
pub fn library_remove_search_history(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    if let Some(q) = arr.first().and_then(|v| v.as_str()) {
        crate::store::remove_search_history(q);
    }
    Ok(Value::Bool(true))
}

/// library:resetSettings(sections?) → Settings
#[tauri::command]
pub fn library_reset_settings(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let sections = arr
        .first()
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        });
    Ok(crate::store::reset_settings(sections))
}

/// library:setSetting(key, value) → Settings(白名单 + 类型校验)
#[tauri::command]
pub fn library_set_setting(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let Some(key) = arr.first().and_then(|v| v.as_str()) else {
        return Ok(crate::store::get_settings());
    };
    let value = arr.get(1).cloned().unwrap_or(Value::Null);
    let settings = crate::store::set_setting(key, &value);
    // 自定义底图:bmedia://local 白名单登记
    if (key == "customBgImage" || key == "uiBgImage") && value.is_string() {
        if let Some(path) = value.as_str().filter(|p| !p.is_empty()) {
            crate::media::cache::register_local_path(path);
        }
    }
    Ok(settings)
}

/// 原通道 `library:syncPlaylist`(P0 桩)。
#[tauri::command]
pub fn library_sync_playlist(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("library:syncPlaylist")
}

/// library:toggleFavorite(song) → {favorited}
#[tauri::command]
pub fn library_toggle_favorite(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let Some(song) = arr.first() else {
        return Ok(serde_json::json!({ "favorited": false }));
    };
    let favorited = crate::store::toggle_favorite(song);
    Ok(serde_json::json!({ "favorited": favorited }))
}

/// library:updatePlaylist(playlist)
#[tauri::command]
pub fn library_update_playlist(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    if let Some(pl) = arr.first() {
        crate::store::update_playlist(pl);
    }
    Ok(Value::Bool(true))
}


// ============================== lyrics (2 个) ==============================

/// 原通道 `lyrics:get`。位置参数:args[0]=Song。
/// 返回 LyricsResult 原样(ipc.ts:1006 不包 ApiResponse)。
#[tauri::command]
pub async fn lyrics_get(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let song = arr.first().cloned().unwrap_or(serde_json::Value::Null);
    Ok(crate::api::lyrics::get_lyrics(&song).await)
}

/// lyrics:setSongOffset(songId, ms|null) → bool
#[tauri::command]
pub fn lyrics_set_song_offset(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let Some(song_id) = arr.first().and_then(|v| v.as_str()) else {
        return Ok(Value::Bool(false));
    };
    let ms = arr.get(1).and_then(|v| v.as_i64());
    if arr.get(1).map(|v| !v.is_null() && !v.is_number()).unwrap_or(false) {
        return Ok(Value::Bool(false));
    }
    crate::store::set_lyric_offset(song_id, ms);
    Ok(Value::Bool(true))
}


// ============================== netease (3 个) ==============================

/// 原通道 `netease:importPlaylist`(P0 桩)。
#[tauri::command]
pub fn netease_import_playlist(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("netease:importPlaylist")
}

/// 原通道 `netease:scrobble`(P0 桩)。
#[tauri::command]
pub fn netease_scrobble(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("netease:scrobble")
}

/// 原通道 `netease:userPlaylists`(P0 桩)。
#[tauri::command]
pub fn netease_user_playlists(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("netease:userPlaylists")
}

/// 原通道 `netease:playRecord`(P0 桩)。
#[tauri::command]
pub fn netease_play_record(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("netease:playRecord")
}


// ============================== pages (1 个) ==============================

/// 原通道 `pages:get`(P0 桩)。
#[tauri::command]
pub fn pages_get(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("pages:get")
}


// ============================== playback (1 个) ==============================

/// playback:saveResume(resume)(ipcRenderer.send 型,无返回值)
#[tauri::command]
pub fn playback_save_resume(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    if let Some(r) = arr.first() {
        crate::store::save_resume(r);
    }
    Ok(Value::Bool(true))
}


// ============================== playlist (1 个) ==============================

/// 原通道 `playlist:importByLink`(P0 桩)。
#[tauri::command]
pub fn playlist_import_by_link(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("playlist:importByLink")
}


// ============================== qishui (7 个) ==============================

/// 原通道 `qishui:account`(P0 桩)。
#[tauri::command]
pub fn qishui_account(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("qishui:account")
}

/// 原通道 `qishui:importPlaylist`(P0 桩)。
#[tauri::command]
pub fn qishui_import_playlist(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("qishui:importPlaylist")
}

/// 原通道 `qishui:logout`(P0 桩)。
#[tauri::command]
pub fn qishui_logout(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("qishui:logout")
}

/// 原通道 `qishui:playlistTracks`(P0 桩)。
#[tauri::command]
pub fn qishui_playlist_tracks(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("qishui:playlistTracks")
}

/// 原通道 `qishui:request`(P0 桩)。
#[tauri::command]
pub fn qishui_request(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("qishui:request")
}

/// 原通道 `qishui:search`(P0 桩)。
#[tauri::command]
pub fn qishui_search(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("qishui:search")
}

/// 原通道 `qishui:userPlaylists`(P0 桩)。
#[tauri::command]
pub fn qishui_user_playlists(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("qishui:userPlaylists")
}


// ============================== qq (4 个) ==============================

/// 原通道 `qq:importPlaylist`(P0 桩)。
#[tauri::command]
pub fn qq_import_playlist(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("qq:importPlaylist")
}

/// 原通道 `qq:recentPlay`(P0 桩)。
#[tauri::command]
pub fn qq_recent_play(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("qq:recentPlay")
}

/// 原通道 `qq:reportRecently`(P0 桩)。
#[tauri::command]
pub fn qq_report_recently(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("qq:reportRecently")
}

/// 原通道 `qq:userPlaylists`(P0 桩)。
#[tauri::command]
pub fn qq_user_playlists(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("qq:userPlaylists")
}


// ============================== search (1 个) ==============================

/// 已接 netease;其余来源(bili/qq/qishui)联想待后续阶段。
#[tauri::command]
pub async fn search_suggest(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let arr = args.as_array().cloned().unwrap_or_default();
    let source = arr.first().and_then(|v| v.as_str()).unwrap_or("");
    let kw = arr.get(1).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if kw.is_empty() || kw.len() > 100 {
        return Ok(Value::Array(Vec::new()));
    }
    if source == "netease" {
        return match crate::api::netease::search_suggest(&kw).await {
            Ok(list) => Ok(list),
            Err(_) => Ok(Value::Array(Vec::new())),
        };
    }
    Ok(Value::Array(Vec::new()))
}


// ============================== settings (1 个) ==============================

/// 原通道 `settings:pickImage`(P0 桩)。
#[tauri::command]
pub fn settings_pick_image(args: serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = args;
    stub("settings:pickImage")
}


// ============================== window (7 个) ==============================

/// P0 实装(原通道 `window:close`):直接关闭 main 窗口(close-ask 状态机 P4 再接)。
#[tauri::command]
pub fn window_close(
    app: tauri::AppHandle,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let _ = args;
    let win = main_window(&app)?;
    win.close().map_err(|e| e.to_string())?;
    Ok(serde_json::Value::Null)
}

/// 原通道 `window:closeDecide`(P0 桩)。
#[tauri::command]
pub fn window_close_decide(
    app: tauri::AppHandle,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    use tauri::Manager;
    let arr = args.as_array().cloned().unwrap_or_default();
    let action = arr.first().and_then(|v| v.as_str()).unwrap_or("cancel");
    match action {
        "quit" => {
            crate::commands::flush_store();
            app.exit(0);
        }
        "tray" => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.hide();
            }
        }
        _ => { /* cancel:保持打开 */ }
    }
    Ok(Value::Bool(true))
}

/// P0 实装(原通道 `window:isFullscreen`):返回 main 窗口全屏状态。
#[tauri::command]
pub fn window_is_fullscreen(
    app: tauri::AppHandle,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let _ = args;
    let win = main_window(&app)?;
    let fullscreen = win.is_fullscreen().map_err(|e| e.to_string())?;
    Ok(serde_json::json!(fullscreen))
}

/// P0 实装(原通道 `window:maximizeToggle`):最大化/还原 main 窗口,返回切换后的状态。
#[tauri::command]
pub fn window_maximize_toggle(
    app: tauri::AppHandle,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let _ = args;
    let win = main_window(&app)?;
    let maximized = win.is_maximized().map_err(|e| e.to_string())?;
    if maximized {
        win.unmaximize().map_err(|e| e.to_string())?;
    } else {
        win.maximize().map_err(|e| e.to_string())?;
    }
    Ok(serde_json::json!(!maximized))
}

/// P0 实装(原通道 `window:minimize`):最小化 main 窗口。
#[tauri::command]
pub fn window_minimize(
    app: tauri::AppHandle,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let _ = args;
    let win = main_window(&app)?;
    win.minimize().map_err(|e| e.to_string())?;
    Ok(serde_json::Value::Null)
}

/// P0 实装(原通道 `window:setFullscreen`):按 args[0] 的 bool 设置 main 窗口全屏。
#[tauri::command]
pub fn window_set_fullscreen(
    app: tauri::AppHandle,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let flag = args
        .get(0)
        .and_then(|v| v.as_bool())
        .ok_or_else(|| "window:setFullscreen 需要 bool 参数".to_string())?;
    let win = main_window(&app)?;
    win.set_fullscreen(flag).map_err(|e| e.to_string())?;
    Ok(serde_json::json!(flag))
}

/// P0 实装(原通道 `window:toggleFullscreen`):切换 main 窗口全屏,返回切换后的状态。
#[tauri::command]
pub fn window_toggle_fullscreen(
    app: tauri::AppHandle,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let _ = args;
    let win = main_window(&app)?;
    let current = win.is_fullscreen().map_err(|e| e.to_string())?;
    win.set_fullscreen(!current).map_err(|e| e.to_string())?;
    Ok(serde_json::json!(!current))
}

/// 退出前强制落盘(由 lib.rs 的 Destroyed 事件调用;防抖窗口内的变更不丢)。
pub fn flush_store() {
    crate::store::save_now();
}

#[cfg(target_os = "windows")]
fn open_path(path: &str) -> std::io::Result<()> {
    std::process::Command::new("explorer").arg(path).spawn().map(|_| ())
}

#[cfg(not(target_os = "windows"))]
fn open_path(path: &str) -> std::io::Result<()> {
    std::process::Command::new("xdg-open").arg(path).spawn().map(|_| ())
}

fn dir_size(p: &std::path::Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(p) {
        for e in entries.flatten() {
            let path = e.path();
            if path.is_file() {
                total += e.metadata().map(|m| m.len()).unwrap_or(0);
            } else if path.is_dir() {
                total += dir_size(&path);
            }
        }
    }
    total
}
