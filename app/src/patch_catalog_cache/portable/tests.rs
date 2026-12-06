use super::*;
use cmrt_core::{AudioEffectPreset, AudioPluginInfo};
use cmrt_tui_core::patch_catalog_cache::cc1::{
    Observation, Record, FORMAT_VERSION as CC1_FORMAT_VERSION,
};
use cmrt_tui_core::patch_catalog_cache::portable::DIR_NAME;
use cmrt_tui_core::patch_catalog_cache::CACHE_FORMAT_VERSION;
use cmrt_tui_core::patch_load::PatchLoadMeasurement;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;

fn plugin(name: &str, plugin_id: &str) -> CachedPlugin {
    CachedPlugin {
        name: name.to_string(),
        plugin_path: format!("C:/{name}.clap"),
        plugin_id: Some(plugin_id.to_string()),
        base: cmrt_runtime::PatchBase::Shared("C:/patches".to_string()),
        dirs: vec!["C:/patches".to_string()],
        source_notices: Vec::new(),
    }
}

pub(super) fn surge() -> CachedPlugin {
    plugin("Surge XT", cmrt_runtime::SURGE_XT_PLUGIN_ID)
}

pub(super) fn sforzando() -> CachedPlugin {
    plugin("Sforzando", cmrt_runtime::SFORZANDO_PLUGIN_ID)
}

pub(super) fn floe() -> CachedPlugin {
    plugin("Floe", cmrt_runtime::FLOE_PLUGIN_ID)
}

fn patch(plugin: &CachedPlugin, display: &str, second_load_ms: u64) -> CachedPatch {
    let info = AudioPluginInfo::new(
        plugin.name.clone(),
        plugin.plugin_path.clone(),
        plugin.plugin_id.clone(),
        plugin.base.clone(),
    );
    CachedPatch {
        audio: info.describe_patch(display, None),
        measurement: PatchLoadMeasurement {
            second_load_ms: Some(second_load_ms),
            ..PatchLoadMeasurement::default()
        },
    }
}

pub(super) fn catalog(rows: &[(CachedPlugin, &str)]) -> CacheFile {
    let mut plugins: Vec<CachedPlugin> = Vec::new();
    for (plugin, _) in rows {
        if !plugins.iter().any(|known| known.name == plugin.name) {
            plugins.push(plugin.clone());
        }
    }
    CacheFile {
        format_version: CACHE_FORMAT_VERSION,
        patches: rows
            .iter()
            .enumerate()
            .map(|(index, (plugin, display))| patch(plugin, display, index as u64))
            .collect(),
        plugins,
        patch_voicings: BTreeMap::new(),
        catalog_notes: Vec::new(),
    }
}

fn cc1_for(catalog: &CacheFile) -> Cc1Cache {
    Cc1Cache {
        format_version: CC1_FORMAT_VERSION,
        records: catalog
            .patches
            .iter()
            .map(|row| {
                Record::new(
                    row.audio.reference.clone(),
                    Observation::MeasurementFailed {
                        routing_unresolved: "test".to_string(),
                        plugin_version: None,
                        error: format!("cc1 of {}", row.audio.reference.display),
                    },
                )
            })
            .collect(),
    }
}

fn effects(entries: &[(&str, &str, &[&str])]) -> AudioEffectCatalog {
    let mut plugins = Vec::new();
    let mut presets = Vec::new();
    for (name, plugin_id, relatives) in entries {
        let root = PathBuf::from(format!("C:/fx/{name}"));
        let info = AudioEffectPluginInfo::new(*name, format!("C:/{name}.clap"), *plugin_id, &root);
        for relative in *relatives {
            presets.push(AudioEffectPreset {
                plugin: info.key.clone(),
                json_key: info.json_key.clone(),
                value: relative.to_string(),
                display: format!("{name}: {relative}"),
                name: relative.to_string(),
                category: "test".to_string(),
                kind: "test".to_string(),
                path: root.join(relative),
            });
        }
        plugins.push(info);
    }
    AudioEffectCatalog::with_entries(plugins, presets)
}

pub(super) struct TempDir(pub(super) PathBuf);

impl TempDir {
    pub(super) fn new(label: &str) -> Self {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "cmrt_test_portable_{label}_{}_{suffix}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub(super) fn portable(&self) -> PathBuf {
        self.0.join(DIR_NAME)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// `portable/` の下の file を、`/` 区切りの相対パスで全部返す。
fn files_under(dir: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in fs::read_dir(&current).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let relative = path.strip_prefix(dir).unwrap();
                found.insert(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    found
}

fn displays(file: &Value, field: &str) -> Vec<String> {
    file[field]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let display = if field == "patches" {
                &row["audio"]["reference"]["display"]
            } else {
                &row["value"]
            };
            display.as_str().unwrap().to_string()
        })
        .collect()
}

fn mixed_catalog() -> CacheFile {
    catalog(&[
        (surge(), "patches_factory/Leads/Factory Lead.fxp"),
        (surge(), "patches_3rdparty/Luna/Pads/Luna Pad.fxp"),
        (surge(), "patches_3rdparty/ironcross32/Bass/Iron Bass.fxp"),
        (
            sforzando(),
            "sfz/Virtual-Playing-Orchestra3/Strings/violin.sfz",
        ),
        (sforzando(), "sfz/Virtual-Playing-Orchestra3/Brass/horn.sfz"),
        (sforzando(), "Free Sounds/Piano/piano.sfz"),
        (
            floe(),
            "Celtic Harp/Celtic Harp Factory Presets/Harp.floe-preset",
        ),
    ])
}

mod installed;
mod partition;
mod portable;
