use super::*;
use cmrt_core::{AudioEffectPreset, AudioPluginInfo};
use cmrt_tui_core::patch_catalog_cache::cc1::{Record, FORMAT_VERSION as CC1_FORMAT_VERSION};
use cmrt_tui_core::patch_catalog_cache::CACHE_FORMAT_VERSION;
use cmrt_tui_core::patch_load::PatchLoadMeasurement;
use serde_json::Value;
use std::collections::BTreeSet;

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

fn surge() -> CachedPlugin {
    plugin("Surge XT", cmrt_runtime::SURGE_XT_PLUGIN_ID)
}

fn sforzando() -> CachedPlugin {
    plugin("Sforzando", cmrt_runtime::SFORZANDO_PLUGIN_ID)
}

fn floe() -> CachedPlugin {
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

fn catalog(rows: &[(CachedPlugin, &str)]) -> CacheFile {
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

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "cmrt_test_by_plugin_{label}_{}_{suffix}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn catalog_path(&self) -> PathBuf {
        self.0.join("catalog.json")
    }

    fn by_plugin(&self) -> PathBuf {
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

/// `by-plugin/` の下の file を、`/` 区切りの相対パスで全部返す。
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

#[test]
fn every_catalog_row_lands_in_exactly_one_file() {
    let temp = TempDir::new("partition");
    let catalog = mixed_catalog();
    let cc1 = cc1_for(&catalog);

    write(
        &temp.catalog_path(),
        &catalog,
        &cc1,
        &AudioEffectCatalog::default(),
    )
    .unwrap();

    let mut written = Vec::new();
    for relative in files_under(&temp.by_plugin()) {
        written.extend(displays(&read(&temp.by_plugin().join(relative)), "patches"));
    }
    written.sort();
    let mut expected: Vec<String> = catalog
        .patches
        .iter()
        .map(|row| row.audio.reference.display.clone())
        .collect();
    expected.sort();
    assert_eq!(written, expected);
}

#[test]
fn bundled_and_manually_installed_follow_preset_origin_and_keep_measurements() {
    let temp = TempDir::new("origin");
    let catalog = mixed_catalog();
    let cc1 = cc1_for(&catalog);

    write(
        &temp.catalog_path(),
        &catalog,
        &cc1,
        &AudioEffectCatalog::default(),
    )
    .unwrap();

    let surge_dir = temp.by_plugin().join("instrument").join("Surge XT");
    let bundled = read(&surge_dir.join("bundled.json"));
    let manually_installed = read(&surge_dir.join("manually-installed.json"));
    assert_eq!(
        displays(&bundled, "patches"),
        [
            "patches_factory/Leads/Factory Lead.fxp",
            "patches_3rdparty/Luna/Pads/Luna Pad.fxp"
        ]
    );
    assert_eq!(
        displays(&manually_installed, "patches"),
        ["patches_3rdparty/ironcross32/Bass/Iron Bass.fxp"]
    );
    assert_eq!(bundled["origin"], "bundled");
    assert_eq!(manually_installed["origin"], "manually-installed");
    assert_eq!(manually_installed["plugin"]["name"], "Surge XT");
    let row = &manually_installed["patches"][0];
    assert_eq!(row["second_load_ms"], 2);
    assert_eq!(
        row["cc1"]["observation"]["error"],
        "cc1 of patches_3rdparty/ironcross32/Bass/Iron Bass.fxp"
    );
    assert_eq!(row["cc1"]["pitch_change_likely"], false);
}

#[test]
fn manually_installed_file_exists_even_when_empty() {
    let temp = TempDir::new("empty_manually_installed");
    let catalog = mixed_catalog();

    write(
        &temp.catalog_path(),
        &catalog,
        &cc1_for(&catalog),
        &AudioEffectCatalog::default(),
    )
    .unwrap();

    let floe = temp.by_plugin().join("instrument").join("Floe");
    assert_eq!(
        displays(&read(&floe.join("bundled.json")), "patches").len(),
        1
    );
    assert!(displays(&read(&floe.join("manually-installed.json")), "patches").is_empty());
}

#[test]
fn sforzando_rows_go_only_to_sfz_library_files() {
    let temp = TempDir::new("sfz");
    let catalog = mixed_catalog();

    write(
        &temp.catalog_path(),
        &catalog,
        &cc1_for(&catalog),
        &AudioEffectCatalog::default(),
    )
    .unwrap();

    assert!(!temp
        .by_plugin()
        .join("instrument")
        .join("Sforzando")
        .exists());
    let vpo = read(
        &temp
            .by_plugin()
            .join("sfz")
            .join("Virtual-Playing-Orchestra3.json"),
    );
    assert_eq!(vpo["library"], "Virtual-Playing-Orchestra3");
    assert_eq!(vpo["origin"], "sfz-library");
    assert_eq!(displays(&vpo, "patches").len(), 2);
    let free = read(&temp.by_plugin().join("sfz").join("Free Sounds.json"));
    assert_eq!(displays(&free, "patches"), ["Free Sounds/Piano/piano.sfz"]);
    let sfz_files: Vec<String> = files_under(&temp.by_plugin())
        .into_iter()
        .filter(|relative| relative.starts_with("sfz/"))
        .collect();
    assert_eq!(
        sfz_files,
        [
            "sfz/Free Sounds.json",
            "sfz/Virtual-Playing-Orchestra3.json"
        ]
    );
}

#[test]
fn files_of_a_plugin_removed_from_the_catalog_do_not_survive_a_rebuild() {
    let temp = TempDir::new("stale");
    let first = mixed_catalog();
    let fx = effects(&[("Old Effect", "example.old-effect", &["a.preset"])]);
    write(&temp.catalog_path(), &first, &cc1_for(&first), &fx).unwrap();
    assert!(temp.by_plugin().join("instrument").join("Floe").exists());
    assert!(temp.by_plugin().join("effect").join("Old Effect").exists());

    let smaller = catalog(&[(surge(), "patches_factory/Leads/Factory Lead.fxp")]);
    write(
        &temp.catalog_path(),
        &smaller,
        &cc1_for(&smaller),
        &AudioEffectCatalog::default(),
    )
    .unwrap();

    assert_eq!(
        files_under(&temp.by_plugin()),
        BTreeSet::from([
            "instrument/Surge XT/bundled.json".to_string(),
            "instrument/Surge XT/manually-installed.json".to_string(),
        ])
    );
    let leftovers: Vec<_> = fs::read_dir(&temp.0)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(DIR_NAME) && name != DIR_NAME)
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn effect_presets_are_split_by_origin_with_an_empty_counterpart() {
    let temp = TempDir::new("effect");
    let instruments = catalog(&[(surge(), "patches_factory/Leads/Factory Lead.fxp")]);
    let fx = effects(&[
        (
            "Unlisted Effect",
            "example.unlisted",
            &["Mine/a.preset", "b.preset"],
        ),
        (
            "Surge XT Effects",
            cmrt_core::surge_fx_preset::SURGE_FX_PLUGIN_ID,
            &["Reverb/Hall.srgfx"],
        ),
    ]);

    write(
        &temp.catalog_path(),
        &instruments,
        &cc1_for(&instruments),
        &fx,
    )
    .unwrap();

    let unlisted = temp.by_plugin().join("effect").join("Unlisted Effect");
    let manually_installed = read(&unlisted.join("manually-installed.json"));
    assert_eq!(
        displays(&manually_installed, "presets"),
        ["Mine/a.preset", "b.preset"]
    );
    assert_eq!(
        manually_installed["plugin"]["plugin_id"],
        "example.unlisted"
    );
    assert_eq!(
        manually_installed["presets"][0]["json_key"],
        "Unlisted Effect preset"
    );
    assert!(displays(&read(&unlisted.join("bundled.json")), "presets").is_empty());
    let surge_fx = temp.by_plugin().join("effect").join("Surge XT Effects");
    assert_eq!(
        displays(&read(&surge_fx.join("bundled.json")), "presets"),
        ["Reverb/Hall.srgfx"]
    );
    assert!(displays(&read(&surge_fx.join("manually-installed.json")), "presets").is_empty());
}

#[test]
fn plugin_and_library_names_become_single_file_names() {
    assert_eq!(file_component("Surge XT"), "Surge XT");
    assert_eq!(file_component("a/b\\c:d"), "a_b_c_d");
    assert_eq!(file_component("trailing. "), "trailing");
    assert_eq!(file_component(""), "_");
}

/// 実機の catalog・cc1.json・effect 置き場から、計測し直さずに `by-plugin/` を一時 dir へ書いて数える。
#[test]
#[ignore = "real catalog cache is required: set CMRT_TEST_CATALOG_CACHE"]
fn installed_catalog_splits_into_files_without_loss() {
    let source = PathBuf::from(std::env::var_os("CMRT_TEST_CATALOG_CACHE").unwrap());
    let catalog: CacheFile = serde_json::from_slice(&fs::read(&source).unwrap()).unwrap();
    let cc1 = Cc1Cache::load_next_to(&source).unwrap().unwrap();
    let effects = AudioEffectCatalog::scan(cmrt_core::builtin_effect_plugins());
    let temp = TempDir::new("installed");

    write(&temp.catalog_path(), &catalog, &cc1, &effects).unwrap();

    let mut patch_rows = 0;
    let mut without_cc1 = 0;
    for relative in files_under(&temp.by_plugin()) {
        let file = read(&temp.by_plugin().join(&relative));
        let field = if file.get("patches").is_some() {
            "patches"
        } else {
            "presets"
        };
        let rows = file[field].as_array().unwrap();
        if field == "patches" {
            patch_rows += rows.len();
            without_cc1 += rows.iter().filter(|row| row["cc1"].is_null()).count();
        }
        println!("{:>6} {relative}", rows.len());
    }
    println!(
        "patch rows {patch_rows} / catalog rows {}",
        catalog.patches.len()
    );
    println!("rows without cc1 {without_cc1}");
    assert_eq!(patch_rows, catalog.patches.len());
}
