//! Surge XT Effects の parameter cache を `portable/` で別の PC へ運ぶ。
//!
//! この cache が無いと effect 一覧に Surge XT Effects の preset が出ない。構築は公式 source を
//! GitHub API で取得して作るので、別の PC では作らず、構築した PC の file を版が一致するときだけ置く。

use std::fs;
use std::path::Path;

use anyhow::Result;
use cmrt_core::surge_fx_preset::{decode_layout_file, SURGE_FX_PLUGIN_ID};

use cmrt_tui_core::patch_catalog_cache::atomic_write;

/// `portable/` 直下での名前。`cache/` での名前と同じ。
pub const FILE_NAME: &str = "surge-fx-param-layouts.json";

/// `portable/` の file を `cache` へ置き、ログに出す結果を返す。失敗しても catalog の準備は止めない。
/// `cache` が既にあれば触らない。`installed_version` は Surge XT Effects が無い PC で `None`。
pub(super) fn place(
    portable: &Path,
    cache: &Path,
    installed_version: impl FnOnce() -> Result<Option<String>>,
) -> String {
    if cache.exists() {
        return "existing".to_string();
    }
    let Ok(bytes) = fs::read(portable.join(FILE_NAME)) else {
        return "absent_in_portable".to_string();
    };
    let file = match decode_layout_file(&bytes) {
        Ok(file) => file,
        Err(error) => return format!("invalid ({error:#})"),
    };
    let installed = match installed_version() {
        Ok(Some(version)) => version,
        Ok(None) => return "no_plugin".to_string(),
        Err(error) => return format!("version_unreadable ({error:#})"),
    };
    if installed != file.plugin_version {
        return format!(
            "version_mismatch (portable={}, installed={installed})",
            file.plugin_version
        );
    }
    match atomic_write::write_bytes(cache, &bytes) {
        Ok(()) => "placed".to_string(),
        Err(error) => format!("write_failed ({error:#})"),
    }
}

/// この PC の Surge XT Effects の版。plugin が無ければ `None`。DLL を開く。
pub(super) fn installed_version() -> Result<Option<String>> {
    let Some(plugin) = cmrt_core::builtin_effect_plugins()
        .into_iter()
        .find(|p| p.plugin_id == SURGE_FX_PLUGIN_ID && Path::new(&p.plugin_path).is_file())
    else {
        return Ok(None);
    };
    let entry = cmrt_core::load_entry(&plugin.plugin_path)?;
    Ok(Some(
        cmrt_core::select_descriptor(&entry, Some(SURGE_FX_PLUGIN_ID))?.version,
    ))
}

#[cfg(test)]
mod tests;
