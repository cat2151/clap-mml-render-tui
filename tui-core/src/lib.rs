//! 画面横断で共有する TUI 基盤プリミティブ。
//!
//! 特定画面（DAW / loop browser / keyboard 等）に依存しない、値ドメインと
//! 共通ウィジェットだけを集約する。
pub mod audio_output;
pub mod bpm;
#[cfg(any(test, feature = "test-support"))]
pub mod buffer_test;
pub mod clipboard;
pub mod generate;
pub mod help_line;
pub mod keyboard_session_state;
pub mod logging;
pub mod memory;
pub mod mixer;
pub mod mixer_overlay;
pub mod navigation;
pub mod patch_catalog_cache;
pub mod patch_load;
pub mod patch_plugins;
pub mod patches;
pub mod play_state;
pub mod playback_session;
pub mod random;
pub mod screen_switch;
pub mod server_profile_badge;
pub mod sound_check_guide;
pub mod startup_progress;
pub mod status;
pub mod text_filter;
pub mod text_input;
pub mod theme;
pub mod ui;
pub mod voicing_layers;
pub mod wav_io;

pub use play_state::PlayState;
