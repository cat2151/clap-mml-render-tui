//! `portable/` の音色の行を、この PC の plugin 一覧で統合 catalog の形に組み直す。
//!
//! 行は「この PC の plugin 一覧で route した plugin key が行の key と一致する」ものだけを残す。
//! 一致しない行を残すと `load_from` が catalog 全体を失敗させる。音色 file の有無では絞らない。
//! CC1 判定は、この PC の plugin の version と判定時の version が一致するものだけを残す（違えば判定なし）。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;

use anyhow::Result;
use cmrt_core::{AudioPluginInfo, PluginKey};
use cmrt_runtime::{CatalogPlugin, SkippedCatalogPlugin};
use serde::Deserialize;
use serde_json::Value;

use super::patch_files;
use cmrt_tui_core::patch_catalog_cache::cc1::{self, Observation, Record};
use cmrt_tui_core::patch_catalog_cache::{
    catalog_notes, collect_patch_voicings, CacheFile, CachedPatch, CachedPlugin,
    CACHE_FORMAT_VERSION,
};
use cmrt_tui_core::patch_plugins::PatchPlugins;

pub(super) struct Conversion {
    pub(super) cache: CacheFile,
    pub(super) cc1: cc1::Cache,
    pub(super) summary: ConvertSummary,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConvertSummary {
    pub patch_count: usize,
    /// この PC に plugin が無い・別の plugin へ route される・load 計測が無い・重複した行。
    pub dropped_patch_count: usize,
    pub cc1_count: usize,
    /// version が違う・分からないので判定なしにした行。
    pub cc1_dropped_count: usize,
    /// 読めなかった file と行。
    pub unreadable_count: usize,
    pub plugin_count: usize,
    /// version を読めなかった plugin（その plugin の行はすべて判定なし）。
    pub version_errors: Vec<String>,
}

#[derive(Deserialize)]
struct File {
    patches: Vec<Value>,
}

pub(super) fn convert(
    portable: &Path,
    plugins: Vec<CatalogPlugin>,
    skipped: &[SkippedCatalogPlugin],
    mut version_of: impl FnMut(&AudioPluginInfo) -> Result<String>,
) -> Result<Conversion> {
    let patch_plugins = PatchPlugins::from_catalog(plugins.clone());
    let mut summary = ConvertSummary {
        plugin_count: plugins.len(),
        ..ConvertSummary::default()
    };
    let mut versions: HashMap<PluginKey, Option<String>> = HashMap::new();
    let mut seen = HashSet::new();
    let mut patches = Vec::new();
    let mut records = Vec::new();
    for (patch, observation) in read_rows(portable, &mut summary.unreadable_count) {
        let reference = &patch.audio.reference;
        let routed = patch_plugins
            .patch_ref(&reference.display)
            .is_ok_and(|routed| routed.plugin == reference.plugin);
        let measured = patch.measurement.second_load_ms.is_some()
            || patch.measurement.second_load_error.is_some();
        if !routed || !measured || !seen.insert(reference.display.clone()) {
            summary.dropped_patch_count += 1;
            continue;
        }
        if let Some(observation) = observation {
            let version = versions.entry(reference.plugin.clone()).or_insert_with(|| {
                let info = patch_plugins.audio_info_for_ref(reference).ok()?;
                version_of(info)
                    .map_err(|error| {
                        summary
                            .version_errors
                            .push(format!("{}: {error:#}", info.name));
                    })
                    .ok()
            });
            if version.is_some() && observation.plugin_version() == version.as_deref() {
                records.push(Record::new(reference.clone(), observation));
            } else {
                summary.cc1_dropped_count += 1;
            }
        }
        patches.push(patch);
    }
    sort_like_build(&mut patches);
    summary.patch_count = patches.len();
    summary.cc1_count = records.len();
    let audios: Vec<_> = patches.iter().map(|patch| patch.audio.clone()).collect();
    let cache = CacheFile {
        format_version: CACHE_FORMAT_VERSION,
        patch_voicings: collect_patch_voicings(&plugins, &audios),
        catalog_notes: catalog_notes(&plugins, skipped),
        plugins: plugins.iter().map(CachedPlugin::from).collect(),
        patches,
    };
    Ok(Conversion {
        cache,
        cc1: cc1::Cache {
            format_version: cc1::FORMAT_VERSION,
            records,
        },
        summary,
    })
}

/// 読めない file・行は数えて飛ばす。行の `cc1` は判定の `observation` だけを取り出す。
fn read_rows(portable: &Path, unreadable: &mut usize) -> Vec<(CachedPatch, Option<Observation>)> {
    let mut rows = Vec::new();
    for path in patch_files(portable) {
        let file = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<File>(&bytes).ok());
        let Some(file) = file else {
            *unreadable += 1;
            continue;
        };
        for mut row in file.patches {
            let observation = row
                .as_object_mut()
                .and_then(|row| row.remove("cc1"))
                .and_then(|cc1| serde_json::from_value(cc1.get("observation")?.clone()).ok());
            match serde_json::from_value::<CachedPatch>(row) {
                Ok(patch) => rows.push((patch, observation)),
                Err(_) => *unreadable += 1,
            }
        }
    }
    rows
}

/// 構築と同じ並び（音色一覧の path 順）にする。
fn sort_like_build(patches: &mut [CachedPatch]) {
    let mut pairs: Vec<(String, String)> = patches
        .iter()
        .map(|patch| {
            (
                patch.audio.reference.display.clone(),
                patch.audio.normalized_display.clone(),
            )
        })
        .collect();
    cmrt_patches::sort_patch_pairs(&mut pairs, cmrt_patches::PatchSortOrder::Path);
    let order: BTreeMap<String, usize> = pairs
        .into_iter()
        .enumerate()
        .map(|(index, (display, _))| (display, index))
        .collect();
    patches.sort_by_key(|patch| order.get(&patch.audio.reference.display).copied());
}
