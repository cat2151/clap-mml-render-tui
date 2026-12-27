//! patch ごとの mono/poly 判定結果を voicing_cache.json に保存する。
//!
//! voicing判定はpatchを切り替えるたびに共有メモリ経由で実プラグインを走らせるため
//! 待ち時間が発生する。同じ patch の判定結果は変わらないので、一度判定したものを
//! ファイルにキャッシュし、以降は判定を省いてpatchの準備だけを行う。
//!
//! キーは patch の相対パス文字列を正規化したもの。fxp を差し替えた場合は
//! キャッシュを消して作り直す想定で、mtime やハッシュによる無効化は行わない。

use anyhow::Result;

pub use cmrt_tui_core::voicing_layers::VoicingCache;

pub fn save_voicing_cache(cache: &VoicingCache) -> Result<()> {
    let Some(path) = super::paths::voicing_cache_path() else {
        return Ok(());
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(cache)?;
    std::fs::write(&path, json)?;
    Ok(())
}

pub fn load_voicing_cache() -> VoicingCache {
    let Some(path) = super::paths::voicing_cache_path() else {
        return VoicingCache::default();
    };
    if !path.exists() {
        return VoicingCache::default();
    }
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
