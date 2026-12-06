//! 音色一覧の各行に要る計測の鍵を挙げ、揃った計測値から統合 catalog と `cc1.json` の行を作る。

use std::collections::HashMap;

use anyhow::{Context, Result};
use cmrt_core::{AudioPatch, PluginKey};
use cmrt_runtime::CatalogPlugin;
use cmrt_tui_core::patch_catalog_cache::cc1::Record;
use cmrt_tui_core::patch_catalog_cache::CachedPatch;
use cmrt_tui_core::patch_load::PatchLoadMeasurement;

use super::cc1::Libraries;
use super::measurement_reuse::{Measured, Wanted};
use super::measurement_store::Key;
use super::measurement_store::SfzWeight;

/// 計測データの鍵に使う plugin の id。id の無い plugin は別の PC で同じ plugin を見つけられないので扱わない。
pub(super) fn plugin_ids(plugins: &[CatalogPlugin]) -> HashMap<PluginKey, String> {
    plugins
        .iter()
        .filter_map(|plugin| {
            let id = plugin.plugin_id.clone()?;
            let key = PluginKey::from_identity(Some(&id), &plugin.plugin_path);
            Some((key, id))
        })
        .collect()
}

fn key(plugin_ids: &HashMap<PluginKey, String>, patch: &AudioPatch) -> Result<Key> {
    let reference = &patch.reference;
    let plugin_id = plugin_ids.get(&reference.plugin).with_context(|| {
        format!(
            "plugin_id の無い plugin の音色は計測データに保存できません: {}",
            reference.display
        )
    })?;
    Ok(Key::new(plugin_id, &reference.display))
}

fn is_drum_kit_candidate(display: &str) -> bool {
    cmrt_core::is_sfz_patch_path(display) || cmrt_core::is_floe_preset_path(display)
}

/// sfz 集計は `.sfz`、drum kit は `.sfz` と Floe preset、CC1 は CLAP を開けた plugin の行だけ。
pub(super) fn wanted(
    patches: &[AudioPatch],
    plugin_ids: &HashMap<PluginKey, String>,
    libraries: &Libraries,
) -> Result<Wanted> {
    let mut wanted = Wanted::default();
    for patch in patches {
        let key = key(plugin_ids, patch)?;
        let display = &patch.reference.display;
        if cmrt_core::is_sfz_patch_path(display) {
            wanted.sfz.push(key.clone());
        }
        if is_drum_kit_candidate(display) {
            wanted.drum_kit.push(key.clone());
        }
        if let Some(version) = libraries.version(&patch.reference.plugin) {
            wanted.cc1.push(Key::with_plugin_version(
                &key.plugin_id,
                &key.display,
                version,
            ));
        }
        wanted.load.push(key);
    }
    Ok(wanted)
}

/// `wanted` で挙げた行の値を `measured` から取り出して組み立てる。`cc1.json` の行は plugin・display 順。
pub(super) fn assemble(
    patches: Vec<AudioPatch>,
    plugin_ids: &HashMap<PluginKey, String>,
    libraries: &Libraries,
    measured: &mut Measured,
) -> Result<(Vec<CachedPatch>, Vec<Record>)> {
    let mut rows = Vec::with_capacity(patches.len());
    let mut records = Vec::with_capacity(patches.len());
    for audio in patches {
        let key = key(plugin_ids, &audio)?;
        let display = &audio.reference.display;
        let mut measurement = PatchLoadMeasurement::default();
        measured
            .load
            .values
            .remove(&key)
            .with_context(|| format!("patch load計測結果がありません: {display}"))?
            .apply_to(&mut measurement);
        if cmrt_core::is_sfz_patch_path(display) {
            let weight = measured
                .sfz
                .values
                .remove(&key)
                .with_context(|| format!("sfz 集計結果がありません: {display}"))?;
            SfzWeight::apply_to(weight, &mut measurement);
        }
        if is_drum_kit_candidate(display) {
            measured
                .drum_kit
                .values
                .remove(&key)
                .with_context(|| format!("drum kit 判定結果がありません: {display}"))?
                .apply_to(&mut measurement);
        }
        let plugin = &audio.reference.plugin;
        let observation = match libraries.version(plugin) {
            Some(version) => measured
                .cc1
                .values
                .remove(&Key::with_plugin_version(&key.plugin_id, display, version))
                .with_context(|| format!("CC1 判定結果がありません: {display}"))?,
            None => libraries.unavailable(plugin),
        };
        records.push(Record::new(audio.reference.clone(), observation));
        rows.push(CachedPatch { audio, measurement });
    }
    records.sort_by(|a, b| {
        (&a.patch.plugin, &a.patch.display).cmp(&(&b.patch.plugin, &b.patch.display))
    });
    Ok((rows, records))
}

#[cfg(test)]
mod tests;
