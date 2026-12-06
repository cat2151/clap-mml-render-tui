use super::*;
use std::collections::BTreeMap;
use std::path::PathBuf;

use cmrt_tui_core::patch_catalog_cache::cc1::Observation;
use cmrt_tui_core::patch_catalog_cache::{CacheFile, CachedPlugin, CACHE_FORMAT_VERSION};
use cmrt_tui_core::patch_plugins::PatchPlugins;

use super::super::measurement_reuse::Filled;
use super::super::measurement_store::{DrumKitAssignment, LoadTimes};
use super::super::{load_from, write_cache};

/// CLAP の file が無いので、CC1 は「開けない plugin」の行になる。
fn sforzando() -> CatalogPlugin {
    CatalogPlugin {
        name: "Sforzando".to_string(),
        plugin_path: "X:/missing/sforzando.clap".to_string(),
        plugin_id: Some(cmrt_runtime::SFORZANDO_PLUGIN_ID.to_string()),
        base: cmrt_runtime::PatchBase::Shared("X:/sfz".to_string()),
        dirs: vec!["X:/sfz".to_string()],
        resolved_patches: None,
        source_notices: Vec::new(),
    }
}

fn filled<V>(values: BTreeMap<Key, V>) -> Filled<V> {
    Filled {
        values,
        from_store: 0,
        imported: 0,
        measured: 0,
    }
}

fn temp_path() -> PathBuf {
    let suffix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "cmrt_catalog_rows_{}_{suffix}.json",
        std::process::id()
    ))
}

#[test]
fn assembled_rows_are_read_back_as_the_catalog_file_type() {
    let plugin = sforzando();
    let info = cmrt_core::AudioPluginInfo::new(
        plugin.name.clone(),
        plugin.plugin_path.clone(),
        plugin.plugin_id.clone(),
        plugin.base.clone(),
    );
    let patches = vec![
        info.describe_patch("Lib/kit.sfz", None),
        info.describe_patch("Lib/piano.sfz", None),
    ];
    let plugin_ids = plugin_ids(std::slice::from_ref(&plugin));
    let patch_plugins = PatchPlugins::from_catalog(vec![plugin.clone()]);
    let libraries = Libraries::open(&patch_plugins, patches.iter().map(|p| &p.reference));
    let wanted = wanted(&patches, &plugin_ids, &libraries).unwrap();
    assert_eq!(wanted.load.len(), 2);
    assert_eq!(wanted.sfz.len(), 2);
    assert_eq!(wanted.drum_kit.len(), 2);
    assert!(
        wanted.cc1.is_empty(),
        "CLAP を開けない plugin は CC1 を測らない"
    );
    let id = cmrt_runtime::SFORZANDO_PLUGIN_ID;
    let (kit, piano) = (Key::new(id, "Lib/kit.sfz"), Key::new(id, "Lib/piano.sfz"));
    let mut measured = Measured {
        load: filled(BTreeMap::from([
            (
                kit.clone(),
                LoadTimes {
                    second_load_ms: Some(12),
                    ..LoadTimes::default()
                },
            ),
            (
                piano.clone(),
                LoadTimes {
                    second_load_ms: Some(30),
                    ..LoadTimes::default()
                },
            ),
        ])),
        sfz: filled(BTreeMap::from([
            (
                kit.clone(),
                Some(SfzWeight {
                    files: 3,
                    bytes: 99,
                }),
            ),
            (piano.clone(), None),
        ])),
        drum_kit: filled(BTreeMap::from([
            (
                kit.clone(),
                DrumKitAssignment {
                    drum_kit: true,
                    drum_kit_notes: Some(vec![36, 38]),
                    ..DrumKitAssignment::default()
                },
            ),
            (piano.clone(), DrumKitAssignment::default()),
        ])),
        cc1: filled(BTreeMap::new()),
    };

    let (rows, records) = assemble(patches, &plugin_ids, &libraries, &mut measured).unwrap();
    let path = temp_path();
    write_cache(
        &path,
        &CacheFile {
            format_version: CACHE_FORMAT_VERSION,
            patches: rows,
            plugins: vec![CachedPlugin::from(&plugin)],
            patch_voicings: BTreeMap::new(),
            catalog_notes: Vec::new(),
        },
    )
    .unwrap();

    let read: CacheFile = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let (snapshot, _) = load_from(&path).unwrap().into_parts();
    let _ = std::fs::remove_file(&path);
    assert_eq!(read.patches.len(), 2);
    let measurements = snapshot.load_measurements();
    let kit = &measurements["Lib/kit.sfz"];
    assert_eq!(kit.second_load_ms, Some(12));
    assert_eq!(kit.sfz_sample_bytes, Some(99));
    assert!(kit.drum_kit);
    assert_eq!(kit.drum_kit_notes, Some(vec![36, 38]));
    let piano = &measurements["Lib/piano.sfz"];
    assert_eq!(piano.second_load_ms, Some(30));
    assert_eq!(piano.sfz_sample_bytes, None);
    assert!(!piano.drum_kit);
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| matches!(
        record.observation,
        Observation::MeasurementFailed {
            plugin_version: None,
            ..
        }
    )));
}

#[test]
fn a_plugin_without_an_id_cannot_be_keyed() {
    let plugin = CatalogPlugin {
        plugin_id: None,
        ..sforzando()
    };
    let info = cmrt_core::AudioPluginInfo::new(
        plugin.name.clone(),
        plugin.plugin_path.clone(),
        None,
        plugin.base.clone(),
    );
    let patches = vec![info.describe_patch("Lib/kit.sfz", None)];
    let patch_plugins = PatchPlugins::from_catalog(vec![plugin.clone()]);
    let libraries = Libraries::open(&patch_plugins, patches.iter().map(|p| &p.reference));

    let error = wanted(&patches, &plugin_ids(&[plugin]), &libraries)
        .err()
        .unwrap();
    assert!(format!("{error:#}").contains("plugin_id"));
}
