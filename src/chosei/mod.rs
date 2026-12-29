//! `/chousei` の候補日をカレンダーで選ぶ作成ページ。
//!
//! ページは日程調整を作るところまでを受け持つ。投稿後の回答と集計は
//! [`crate::commands::chosei`] がDiscord上で処理する。

pub mod config;
pub mod http;
pub mod store;
