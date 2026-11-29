//! 平台 API 客户端层(P1:网易云音乐核心端口)。
//!
//! 当前阶段尚未在 lib.rs 中挂载;由 `src-tauri/tests/netease_duipai.rs` 通过
//! `#[path = "../src/api/mod.rs"]` 纳入测试构建。后续接线时在 lib.rs 中
//! 声明 `pub mod api;` 即可,无需改动本模块。
#![allow(dead_code)]

pub mod netease_crypto;
pub mod netease;
pub mod http;
