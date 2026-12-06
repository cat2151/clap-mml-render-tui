//! `portable/` の音色の行から、計測データと同じ鍵と値を読み出す。
//!
//! 別の PC から持ってきた `portable/` も読むので、読めない file は飛ばして残りを使う。

use std::fs;
use std::path::{Path, PathBuf};

use cmrt_tui_core::patch_catalog_cache::cc1::Observation;
use cmrt_tui_core::patch_catalog_cache::CachedPatch;
use serde::Deserialize;
use serde_json::Value;

use super::super::measurement_reuse::Portable;
use super::super::measurement_store::{DrumKitAssignment, Key, LoadTimes, SfzWeight};
use super::super::report_progress;
use super::{INSTRUMENT_DIR, SFZ_DIR};

#[derive(Deserialize)]
struct File {
    plugin: Plugin,
    patches: Vec<Value>,
}

#[derive(Deserialize)]
struct Plugin {
    plugin_id: String,
}

/// `dir` が無ければ空。
pub(in crate::patch_catalog_cache) fn read(dir: &Path) -> Portable {
    let mut portable = Portable::default();
    let mut unreadable = 0;
    for path in patch_files(dir) {
        let file = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<File>(&bytes).ok());
        let Some(file) = file else {
            unreadable += 1;
            report_progress(format!(
                "portable/ の file を読めないので飛ばします: {}",
                path.display()
            ));
            continue;
        };
        for row in file.patches {
            if add_row(&mut portable, &file.plugin.plugin_id, row).is_none() {
                unreadable += 1;
            }
        }
    }
    if unreadable > 0 {
        report_progress(format!("portable/ の読めない file・行: {unreadable}件"));
    }
    portable
}

/// `instrument/<plugin>/*.json` と `sfz/*.json`。effect の file は計測を持たない。
fn patch_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = json_files(&dir.join(SFZ_DIR));
    if let Ok(entries) = fs::read_dir(dir.join(INSTRUMENT_DIR)) {
        for entry in entries.flatten() {
            files.extend(json_files(&entry.path()));
        }
    }
    files.sort();
    files
}

fn json_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "json"))
        .collect()
}

/// 行を読めなければ `None`。
fn add_row(portable: &mut Portable, plugin_id: &str, mut row: Value) -> Option<()> {
    let observation = row.as_object_mut()?.remove("cc1").and_then(|cc1| {
        serde_json::from_value::<Observation>(cc1.get("observation")?.clone()).ok()
    });
    let patch = serde_json::from_value::<CachedPatch>(row).ok()?;
    let display = patch.audio.reference.display.as_str();
    let measurement = &patch.measurement;
    let key = Key::new(plugin_id, display);
    portable
        .load
        .insert(key.clone(), LoadTimes::from_measurement(measurement));
    let sfz = cmrt_core::is_sfz_patch_path(display);
    if sfz {
        portable
            .sfz
            .insert(key.clone(), SfzWeight::from_measurement(measurement));
    }
    if sfz || cmrt_core::is_floe_preset_path(display) {
        portable
            .drum_kit
            .insert(key, DrumKitAssignment::from_measurement(measurement));
    }
    // version の分からない判定は、今の plugin の判定か見分けられないので使わない。
    if let Some(observation) = observation {
        if let Some(version) = observation.plugin_version() {
            let key = Key::with_plugin_version(plugin_id, display, version);
            portable.cc1.insert(key, observation);
        }
    }
    Some(())
}

#[cfg(test)]
mod tests;
