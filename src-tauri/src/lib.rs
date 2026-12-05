//! BiliMusic Tauri 2 应用入口(P0 桥接脚手架)。
//!
//! P0 不引入任何插件、托盘、悬浮窗或登录窗;窗口行为只用 tauri.conf.json 的默认配置。

mod commands;
pub mod store;

pub mod api;
pub mod media;

use commands::*;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            // api (34)
            api_artist_detail,
            api_artist_songs,
            api_bili_search,
            api_bili_suggest,
            api_chart_catalog,
            api_chart_songs,
            api_comments,
            api_desktop_sources,
            api_find_artist,
            api_get_recognize_token,
            api_kugou_artist_songs,
            api_kugou_search,
            api_kugou_search_artists,
            api_kugou_search_playlists,
            api_netease_artist_detail,
            api_netease_artist_songs,
            api_netease_find_artist,
            api_netease_personalized,
            api_netease_playlist_meta,
            api_netease_playlist_songs,
            api_netease_search,
            api_netease_search_artists,
            api_netease_search_playlists,
            api_qq_artist_songs,
            api_qq_search,
            api_qq_search_artists,
            api_qq_search_playlists,
            api_recognize_audio,
            api_set_recognize_token,
            api_song_climax,
            api_song_detail,
            api_song_hot,
            api_song_wiki,
            api_source_playlist_songs,
            // app (13)
            app_backup_create,
            app_check_update,
            app_clear_cache,
            app_copy,
            app_factory_reset,
            app_open_cache_dir,
            app_open_external,
            app_pick_local_audio,
            app_pick_lyric_file,
            app_relaunch,
            app_restore_backup,
            app_set_window_effect,
            app_version,
            // audio (1)
            audio_prepare,
            // auth (17)
            auth_bili_cookie_login,
            auth_bili_logout,
            auth_bili_qrpoll,
            auth_bili_qrstart,
            auth_bili_web_login,
            auth_kg_logout,
            auth_kg_qrpoll,
            auth_kg_qrstart,
            auth_ne_captcha,
            auth_ne_login_captcha,
            auth_ne_login_password,
            auth_ne_logout,
            auth_ne_qrpoll,
            auth_ne_qrstart,
            auth_ne_web_login,
            auth_qq_logout,
            auth_qq_web_login,
            // bili (6)
            bili_fav_folders,
            bili_fav_page,
            bili_history_page,
            bili_import_fav,
            bili_import_history,
            bili_report_watch,
            // disguise (3)
            disguise_create,
            disguise_icon,
            disguise_presets,
            // download (7)
            download_add,
            download_cancel,
            download_choose_dir,
            download_clear,
            download_open_dir,
            download_open_file,
            download_remove_record,
            // float (11)
            float_control,
            float_fit_width,
            float_menu_close,
            float_menu_get,
            float_menu_open,
            float_menu_set,
            float_open_main,
            float_reset_bounds,
            float_set_bounds,
            float_show,
            float_state,
            // kugou (2)
            kugou_import_playlist,
            kugou_user_playlists,
            // library (20)
            library_add_listen_time,
            library_add_recent,
            library_add_search_history,
            library_add_song,
            library_add_to_playlist,
            library_clear_recent,
            library_clear_search_history,
            library_create_playlist,
            library_dedupe_favorites,
            library_delete_playlist,
            library_get,
            library_get_favorites,
            library_import_source_playlist,
            library_remove_from_playlist,
            library_remove_search_history,
            library_reset_settings,
            library_set_setting,
            library_sync_playlist,
            library_toggle_favorite,
            library_update_playlist,
            // lyrics (2)
            lyrics_get,
            lyrics_set_song_offset,
            // netease (4)
            netease_import_playlist,
            netease_play_record,
            netease_scrobble,
            netease_user_playlists,
            // pages (1)
            pages_get,
            // playback (1)
            playback_save_resume,
            // playlist (1)
            playlist_import_by_link,
            // qishui (7)
            qishui_account,
            qishui_import_playlist,
            qishui_logout,
            qishui_playlist_tracks,
            qishui_request,
            qishui_search,
            qishui_user_playlists,
            // qq (4)
            qq_import_playlist,
            qq_recent_play,
            qq_report_recently,
            qq_user_playlists,
            // search (1)
            search_suggest,
            // settings (1)
            settings_pick_image,
            // window (7)
            window_close,
            window_close_decide,
            window_is_fullscreen,
            window_maximize_toggle,
            window_minimize,
            window_set_fullscreen,
            window_toggle_fullscreen,
        ])
        // bmedia:// 自定义协议(封面代理/本地文件/远程流代理)。
        // 异步注册:handler 内部走 async(远程抓取),用 responder 回填响应。
        .register_asynchronous_uri_scheme_protocol("bmedia", |_ctx, request, responder| {
            tauri::async_runtime::spawn(async move {
                responder.respond(media::protocol::handle_bmedia(request).await);
            });
        })
        .setup(|app| {
            // 注册 B站字幕 hook 给歌词聚合层(避免 lyrics 模块静态依赖 bilibili)
            crate::api::lyrics::install_bili_subtitle_hook(crate::api::bilibili::bili_subtitle_hook);
            // 音频缓存目录(app_data_dir/cache/audio),与 Electron userData 布局一致
            let data_dir = app.path().app_data_dir()?;
            // 曲库持久化初始化(library.json 读写;原 Electron 布局 %APPDATA%/BiliMusic)
            store::init(data_dir.clone())?;
            media::cache::init(data_dir)?;
            Ok(())
        })
        // 退出时强制落盘(防抖窗口内未写盘的变更不丢)
        .on_window_event(|_w, ev| {
            if let tauri::WindowEvent::Destroyed = ev {
                crate::commands::flush_store();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
