//! CC1 判定の鍵にする plugin の version。判定を書く構築と、判定を引き当てる側で同じ値にする。

use anyhow::Result;

/// この PC の plugin を開き、descriptor の version を読む。
pub fn installed_version(info: &cmrt_core::AudioPluginInfo) -> Result<String> {
    let entry = cmrt_core::load_entry(&info.plugin_path)?;
    let descriptor = cmrt_core::select_descriptor(&entry, info.plugin_id.as_deref())?;
    Ok(descriptor.version)
}
