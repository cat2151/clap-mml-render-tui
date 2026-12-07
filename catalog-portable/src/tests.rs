use super::*;
use cmrt_core::AudioPluginInfo;
use cmrt_runtime::PatchBase;
use cmrt_tui_core::patch_catalog_cache::{load_from, CachedPatch};
use cmrt_tui_core::patch_load::PatchLoadMeasurement;
use serde_json::{json, Value};

const SURGE_VERSION: &str = "1.3.4";

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "cmrt_test_portable_import_{label}_{}_{suffix}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn plugin(name: &str, plugin_id: &str) -> CatalogPlugin {
    CatalogPlugin {
        name: name.to_string(),
        plugin_path: format!("X:/{name}.clap"),
        plugin_id: Some(plugin_id.to_string()),
        base: PatchBase::Shared("X:/patches".to_string()),
        dirs: vec!["X:/patches".to_string()],
        resolved_patches: None,
        source_notices: Vec::new(),
    }
}

fn surge() -> CatalogPlugin {
    plugin("Surge XT", cmrt_runtime::SURGE_XT_PLUGIN_ID)
}

/// 持ってきた `portable/` にはあるが、この PC には無い plugin。
fn floe() -> CatalogPlugin {
    plugin("Floe", cmrt_runtime::FLOE_PLUGIN_ID)
}

fn row(plugin: &CatalogPlugin, display: &str, cc1_version: Option<&str>) -> Value {
    let info = AudioPluginInfo::new(
        plugin.name.clone(),
        plugin.plugin_path.clone(),
        plugin.plugin_id.clone(),
        plugin.base.clone(),
    );
    let patch = CachedPatch {
        audio: info.describe_patch(display, None),
        measurement: PatchLoadMeasurement {
            second_load_ms: Some(10),
            ..PatchLoadMeasurement::default()
        },
    };
    let mut row = serde_json::to_value(patch).unwrap();
    if let Some(version) = cc1_version {
        row["cc1"] = json!({
            "pitch_change_likely": false,
            "observation": {
                "method": "routing",
                "plugin_version": version,
                "classification": "unconnected",
                "evidence": format!("checked {display}"),
            },
        });
    }
    row
}

fn file(plugin: &CatalogPlugin, rows: Vec<Value>) -> Vec<u8> {
    serde_json::to_vec_pretty(&json!({
        "format_version": 2,
        "plugin": {"name": plugin.name, "plugin_id": plugin.plugin_id},
        "origin": "bundled",
        "patches": rows,
    }))
    .unwrap()
}

const SURGE_LEAD: &str = "patches_factory/Leads/Lead.fxp";
const SURGE_PAD: &str = "patches_3rdparty/Luna/Pads/Pad.fxp";
const SURGE_BASS: &str = "patches_factory/Basses/Bass.fxp";
const FLOE_HARP: &str = "Celtic Harp/Factory/Harp.floe-preset";

/// cat-music-patterns の `cmrt-portable/` と同じ形（目次つき）。Floe の行はこの PC では落ちる。
fn write_export(dir: &Path) {
    let surge = surge();
    let floe = floe();
    let files: Vec<(&str, Vec<u8>)> = vec![
        (
            "instrument/Surge XT/bundled.json",
            file(
                &surge,
                vec![
                    row(&surge, SURGE_LEAD, Some(SURGE_VERSION)),
                    row(&surge, SURGE_BASS, Some("1.3.3")),
                ],
            ),
        ),
        (
            "instrument/Surge XT/manually-installed.json",
            file(&surge, vec![row(&surge, SURGE_PAD, None)]),
        ),
        (
            "instrument/Floe/bundled.json",
            file(&floe, vec![row(&floe, FLOE_HARP, Some("1.0.0"))]),
        ),
        (
            "effect/Shu/bundled.json",
            br#"{"format_version":2,"presets":[]}"#.to_vec(),
        ),
    ];
    let index = Index {
        format_version: INDEX_FORMAT_VERSION,
        files: files.iter().map(|(name, _)| name.to_string()).collect(),
    };
    for (relative, bytes) in &files {
        let path = dir.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    fs::write(
        dir.join(INDEX_FILE),
        serde_json::to_vec_pretty(&index).unwrap(),
    )
    .unwrap();
}

fn surge_version(info: &cmrt_core::AudioPluginInfo) -> Result<String> {
    anyhow::ensure!(info.name == "Surge XT", "not installed: {}", info.name);
    Ok(SURGE_VERSION.to_string())
}

fn this_pc() -> (Vec<CatalogPlugin>, Vec<SkippedCatalogPlugin>) {
    (vec![surge()], Vec::new())
}

fn summary(prepared: Prepared) -> PrepareSummary {
    match prepared {
        Prepared::Converted(summary) => summary,
        Prepared::Existing => panic!("catalog was not converted"),
    }
}

#[test]
fn fetched_portable_becomes_a_loadable_catalog_without_absent_plugins_or_stale_cc1() {
    let checkout = TempDir::new("checkout");
    write_export(&checkout.0);
    let app = TempDir::new("app");

    let summary = summary(
        prepare_with(
            &app.0,
            &Source::Dir(checkout.0.clone()),
            this_pc,
            surge_version,
        )
        .unwrap(),
    );

    assert_eq!(
        summary.fetched,
        Some(FetchSummary {
            file_count: 4,
            byte_count: summary.fetched.as_ref().unwrap().byte_count,
        })
    );
    assert!(dir(&app.0).join("instrument/Floe/bundled.json").is_file());
    assert_eq!(summary.conversion.patch_count, 3);
    assert_eq!(summary.conversion.dropped_patch_count, 1);
    assert_eq!(summary.conversion.cc1_count, 1);
    assert_eq!(summary.conversion.cc1_dropped_count, 1);
    assert_eq!(summary.conversion.unreadable_count, 0);

    let catalog = app.0.join(CACHE_RELATIVE_PATH);
    let (snapshot, _) = load_from(&catalog).unwrap().into_parts();
    let mut displays: Vec<_> = snapshot
        .audio_patches()
        .iter()
        .map(|patch| patch.reference.display.as_str())
        .collect();
    displays.sort();
    assert_eq!(displays, [SURGE_PAD, SURGE_BASS, SURGE_LEAD]);
    let cc1 = cc1::Cache::load_next_to(&catalog).unwrap().unwrap();
    let judged: Vec<_> = cc1
        .records
        .iter()
        .map(|record| record.patch.display.as_str())
        .collect();
    assert_eq!(judged, [SURGE_LEAD]);
}

#[test]
fn local_portable_is_used_without_fetching() {
    let app = TempDir::new("local");
    write_export(&dir(&app.0));

    let summary = summary(
        prepare_with(
            &app.0,
            &Source::Dir(app.0.join("no-such-checkout")),
            this_pc,
            surge_version,
        )
        .unwrap(),
    );

    assert_eq!(summary.fetched, None);
    assert_eq!(summary.conversion.patch_count, 3);
    assert!(load_from(&app.0.join(CACHE_RELATIVE_PATH)).is_ok());
}

#[test]
fn existing_catalog_is_left_alone() {
    let app = TempDir::new("existing");
    let catalog = app.0.join(CACHE_RELATIVE_PATH);
    fs::create_dir_all(catalog.parent().unwrap()).unwrap();
    fs::write(&catalog, b"kept").unwrap();

    let prepared = prepare_with(
        &app.0,
        &Source::Dir(app.0.join("no-such-checkout")),
        || panic!("plugins must not be resolved"),
        surge_version,
    )
    .unwrap();

    assert!(matches!(prepared, Prepared::Existing));
    assert_eq!(fs::read(&catalog).unwrap(), b"kept");
    assert!(!dir(&app.0).exists());
}

#[test]
fn failed_fetch_writes_nothing() {
    let checkout = TempDir::new("broken");
    write_export(&checkout.0);
    fs::remove_file(checkout.0.join("instrument/Floe/bundled.json")).unwrap();
    let app = TempDir::new("broken_app");

    let error = prepare_with(
        &app.0,
        &Source::Dir(checkout.0.clone()),
        this_pc,
        surge_version,
    )
    .err()
    .unwrap();

    assert!(format!("{error:#}").contains("Floe"), "{error:#}");
    assert!(!dir(&app.0).exists());
    assert!(!app.0.join(CACHE_RELATIVE_PATH).exists());
}

#[test]
fn index_paths_outside_portable_are_rejected() {
    for relative in [
        "../x.json",
        "a//b.json",
        "X:/x.json",
        "a\\b.json",
        "./a.json",
        "",
    ] {
        assert!(
            fetch::checked_relative(relative).is_err(),
            "{relative:?} was accepted"
        );
    }
    assert_eq!(
        fetch::checked_relative("instrument/Surge XT/bundled.json").unwrap(),
        Path::new("instrument")
            .join("Surge XT")
            .join("bundled.json")
    );
}

#[test]
fn urls_escape_file_names_but_keep_separators() {
    assert_eq!(
        fetch::url("https://example.com/cmrt-portable", "sfz/Free Sounds.json"),
        "https://example.com/cmrt-portable/sfz/Free%20Sounds.json"
    );
    assert_eq!(
        Source::parse("https://example.com/cmrt-portable/"),
        Source::Url("https://example.com/cmrt-portable".to_string())
    );
    assert_eq!(
        Source::parse("X:/cat-music-patterns/cmrt-portable"),
        Source::Dir(PathBuf::from("X:/cat-music-patterns/cmrt-portable"))
    );
}

/// 実機の plugin と取得元で変換する。`CMRT_PORTABLE_SOURCE` に `cmrt-portable/` の dir か URL を渡すと走る。
/// 書くのは一時 dir だけで、この PC の catalog には触れない。
#[test]
#[ignore = "実機の plugin と取得元が要る"]
fn converts_real_portable_from_source() {
    let Ok(location) = std::env::var(SOURCE_ENV) else {
        eprintln!("{SOURCE_ENV} が無いので skip");
        return;
    };
    let cfg = Config::load().unwrap();
    let app = TempDir::new("real");
    let summary = summary(prepare(&cfg, &app.0, &Source::parse(&location)).unwrap());
    println!("{}", summary.log_line());
    for error in &summary.conversion.version_errors {
        println!("version error: {error}");
    }
    let started = Instant::now();
    let (snapshot, voicings) = load_from(&app.0.join(CACHE_RELATIVE_PATH))
        .unwrap()
        .into_parts();
    println!(
        "load_from ok: patches={} voicings={} notes={:?} load_ms={}",
        snapshot.audio_patches().len(),
        voicings.len(),
        snapshot.catalog_notes(),
        started.elapsed().as_millis()
    );
    if let Ok(dump) = std::env::var("CMRT_PORTABLE_DUMP_DIR") {
        let cache = app.0.join(CACHE_RELATIVE_PATH);
        fs::create_dir_all(&dump).unwrap();
        fs::copy(&cache, Path::new(&dump).join("catalog.json")).unwrap();
        fs::copy(
            cache.with_file_name(cc1::FILE_NAME),
            Path::new(&dump).join(cc1::FILE_NAME),
        )
        .unwrap();
    }
}
