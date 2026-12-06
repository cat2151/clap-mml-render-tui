//! CC1 判定の鍵にする plugin の version。判定を書く構築と、判定を引き当てる側で同じ値にする。

use std::fs;
use std::path::Path;

use anyhow::{ensure, Context, Result};

pub const OBXF_PLUGIN_ID: &str = "org.surge-synth-team.OB-Xf";
pub const OBXF_VERSION: &str = "1.0.3.1223e6f";

/// この PC の plugin を開き、descriptor の version から判定の鍵の version を得る。
pub fn installed_version(info: &cmrt_core::AudioPluginInfo) -> Result<String> {
    let entry = cmrt_core::load_entry(&info.plugin_path)?;
    let descriptor = cmrt_core::select_descriptor(&entry, info.plugin_id.as_deref())?;
    Ok(assessed_version(
        &descriptor.id,
        &descriptor.version,
        &info.plugin_path,
    ))
}

/// 判定に書き、保存済みの判定を引き当てる鍵にも使う version。OB-Xf の判定は build 識別子まで書くので、
/// 鍵も同じ値にしないと、保存済みの判定を毎回引き当て損ねる。
pub fn assessed_version(id: &str, descriptor_version: &str, plugin_path: &str) -> String {
    if id == OBXF_PLUGIN_ID && verify_obxf_build(descriptor_version, plugin_path).is_ok() {
        OBXF_VERSION.to_string()
    } else {
        descriptor_version.to_string()
    }
}

pub fn verify_obxf_build(descriptor_version: &str, plugin_path: &str) -> Result<()> {
    if descriptor_version == OBXF_VERSION {
        return Ok(());
    }
    // The investigated Windows build advertises 1.0.3 in the descriptor and
    // embeds the full build identifier it logs on instantiation.
    ensure!(
        descriptor_version == "1.0.3" && Path::new(plugin_path).is_file(),
        "OB-Xf CC1 routing has not been verified for {descriptor_version}"
    );
    let binary = fs::read(plugin_path).context("cannot read OB-Xf build identifier")?;
    let marker = b"1.0.3.1223e6f\0";
    ensure!(
        binary.windows(marker.len()).any(|window| window == marker),
        "OB-Xf CC1 routing has not been verified for this {descriptor_version} build"
    );
    Ok(())
}

#[cfg(test)]
mod tests;
