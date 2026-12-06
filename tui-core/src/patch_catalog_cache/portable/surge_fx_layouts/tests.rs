use super::*;
use std::path::PathBuf;

const VERSION: &str = "1.3.4";

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "cmrt_test_surge_fx_layouts_{label}_{}_{suffix}",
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

fn layouts(version: &str) -> Vec<u8> {
    let revision = "0".repeat(40);
    serde_json::to_vec(&serde_json::json!({
        "format_version": 2,
        "generator_version": cmrt_core::surge_fx_preset::PARAM_LAYOUT_GENERATOR_VERSION,
        "plugin_version": version,
        "source_tag": format!("release_xt_{version}"),
        "source_revision": revision,
        "sst_effects_revision": revision,
        "layouts": [{
            "fx_type": 1,
            "display_name": "Delay",
            "posy_offset": vec![0; 12],
            "active": vec![false; 12],
            "names": vec![""; 12],
        }],
    }))
    .unwrap()
}

/// `portable/` に file を置いた dir と、置き先の cache のパス。
fn setup(label: &str, portable_file: Option<Vec<u8>>) -> (TempDir, PathBuf, PathBuf) {
    let temp = TempDir::new(label);
    let portable = temp.0.join("portable");
    fs::create_dir_all(&portable).unwrap();
    if let Some(bytes) = portable_file {
        fs::write(portable.join(FILE_NAME), bytes).unwrap();
    }
    let cache = temp
        .0
        .join(cmrt_core::surge_fx_preset::PARAM_LAYOUT_CACHE_RELATIVE_PATH);
    (temp, portable, cache)
}

fn installed(version: &str) -> impl FnOnce() -> Result<Option<String>> + '_ {
    move || Ok(Some(version.to_string()))
}

#[test]
fn file_name_matches_the_cache_that_the_server_reads() {
    assert_eq!(
        Path::new(cmrt_core::surge_fx_preset::PARAM_LAYOUT_CACHE_RELATIVE_PATH)
            .file_name()
            .unwrap(),
        FILE_NAME
    );
}

#[test]
fn matching_version_is_placed_unchanged() {
    let (_temp, portable, cache) = setup("match", Some(layouts(VERSION)));
    assert_eq!(place(&portable, &cache, installed(VERSION)), "placed");
    assert_eq!(fs::read(&cache).unwrap(), layouts(VERSION));
}

#[test]
fn other_version_is_not_placed() {
    let (_temp, portable, cache) = setup("mismatch", Some(layouts("1.3.3")));
    let outcome = place(&portable, &cache, installed(VERSION));
    assert!(outcome.starts_with("version_mismatch"), "{outcome}");
    assert!(!cache.exists());
}

#[test]
fn existing_cache_is_left_alone_without_reading_the_plugin() {
    let (_temp, portable, cache) = setup("existing", Some(layouts(VERSION)));
    fs::create_dir_all(cache.parent().unwrap()).unwrap();
    fs::write(&cache, b"built here").unwrap();
    let outcome = place(&portable, &cache, || -> Result<Option<String>> {
        panic!("must not open the plugin")
    });
    assert_eq!(outcome, "existing");
    assert_eq!(fs::read(&cache).unwrap(), b"built here");
}

#[test]
fn missing_portable_file_or_plugin_places_nothing() {
    let (_temp, portable, cache) = setup("absent", None);
    assert_eq!(
        place(&portable, &cache, installed(VERSION)),
        "absent_in_portable"
    );
    let (_temp, portable, cache) = setup("no_plugin", Some(layouts(VERSION)));
    assert_eq!(place(&portable, &cache, || Ok(None)), "no_plugin");
    assert!(!cache.exists());
}

#[test]
fn invalid_portable_file_is_not_placed() {
    let (_temp, portable, cache) = setup("invalid", Some(b"not json".to_vec()));
    let outcome = place(&portable, &cache, installed(VERSION));
    assert!(outcome.starts_with("invalid"), "{outcome}");
    assert!(!cache.exists());
}
