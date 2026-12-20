use super::*;
use crate::patch_catalog_cache::portable::tests::TempDir;
use serde_json::Value;

fn write_file(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn read_index(destination: &Path) -> Vec<String> {
    let index: Value =
        serde_json::from_slice(&fs::read(destination.join(INDEX_FILE)).unwrap()).unwrap();
    assert_eq!(index["format_version"], INDEX_FORMAT_VERSION);
    index["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn export_copies_every_file_and_lists_them_in_index() {
    let temp = TempDir::new("export");
    let portable = temp.portable();
    write_file(&portable, "instrument/Surge XT/bundled.json", "surge");
    write_file(
        &portable,
        "instrument/Surge XT/manually-installed.json",
        "[]",
    );
    write_file(&portable, "sfz/Piano.json", "piano");
    let checkout = temp.0.join("checkout");
    fs::create_dir_all(&checkout).unwrap();

    let summary = export(&portable, &checkout).unwrap();

    let destination = checkout.join(EXPORT_DIR_NAME);
    assert_eq!(summary.destination, destination);
    assert_eq!(summary.file_count, 3);
    assert_eq!(
        summary.byte_count,
        ("surge".len() + "[]".len() + "piano".len()) as u64
    );
    assert_eq!(
        read_index(&destination),
        [
            "instrument/Surge XT/bundled.json",
            "instrument/Surge XT/manually-installed.json",
            "sfz/Piano.json",
        ]
    );
    assert_eq!(
        fs::read_to_string(destination.join("sfz/Piano.json")).unwrap(),
        "piano"
    );
}

#[test]
fn export_removes_files_that_left_portable() {
    let temp = TempDir::new("export_replace");
    let portable = temp.portable();
    write_file(&portable, "instrument/Old/bundled.json", "old");
    let checkout = temp.0.join("checkout");
    fs::create_dir_all(&checkout).unwrap();
    export(&portable, &checkout).unwrap();

    fs::remove_dir_all(&portable).unwrap();
    write_file(&portable, "instrument/New/bundled.json", "new");
    export(&portable, &checkout).unwrap();

    let destination = checkout.join(EXPORT_DIR_NAME);
    assert!(!destination.join("instrument/Old").exists());
    assert_eq!(read_index(&destination), ["instrument/New/bundled.json"]);
    let leftovers: Vec<_> = fs::read_dir(&checkout)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(leftovers, [EXPORT_DIR_NAME]);
}

#[test]
fn export_without_portable_tells_to_build_first() {
    let temp = TempDir::new("export_missing");
    let error = export(&temp.portable(), &temp.0).unwrap_err().to_string();
    assert!(error.contains(BUILD_COMMAND), "{error}");
    assert!(!temp.0.join(EXPORT_DIR_NAME).exists());
}

#[test]
fn missing_or_empty_key_shows_key_name_and_example() {
    let config_path = Path::new("config.toml");
    for text in [
        "sample_rate = 48000\n",
        "cat_music_patterns_dir = ''\n",
        "cat_music_patterns_dir = '  '\n",
    ] {
        let error = checkout_dir(text, config_path).unwrap_err().to_string();
        assert!(error.contains(CONFIG_KEY), "{error}");
        assert!(error.contains(CONFIG_EXAMPLE), "{error}");
        assert_eq!(configured_checkout(text, config_path).unwrap(), None);
    }
}

#[test]
fn building_exports_only_when_the_checkout_is_configured() {
    let temp = TempDir::new("export_after_build");
    let _env = crate::test_utils::set_local_dir_envs(&temp.0);
    let portable = crate::patch_catalog_cache::portable::dir().unwrap();
    write_file(&portable, "sfz/Piano.json", "piano");
    let config_path = crate::config::config_file_path().unwrap();
    let checkout = temp.0.join("checkout");
    fs::create_dir_all(&checkout).unwrap();

    assert_eq!(export_portable_if_configured().unwrap(), None);

    let dir = checkout.to_string_lossy().replace('\\', "/");
    fs::write(&config_path, format!("{CONFIG_KEY} = '{dir}'\n")).unwrap();
    let summary = export_portable_if_configured().unwrap().unwrap();
    assert_eq!(summary.file_count, 1);
    assert_eq!(read_index(&summary.destination), ["sfz/Piano.json"]);

    fs::write(&config_path, format!("{CONFIG_KEY} = '{dir}/absent'\n")).unwrap();
    assert!(export_portable_if_configured().is_err());
}

#[test]
fn relative_or_absent_checkout_is_an_error() {
    let config_path = Path::new("config.toml");
    let error = checkout_dir(
        "cat_music_patterns_dir = 'cat-music-patterns'\n",
        config_path,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("フルパス"), "{error}");

    let temp = TempDir::new("export_absent");
    let absent = temp.0.join("absent").to_string_lossy().replace('\\', "/");
    let error = checkout_dir(
        &format!("cat_music_patterns_dir = '{absent}'\n"),
        config_path,
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("dir がありません"), "{error}");
}

#[test]
fn configured_checkout_is_returned() {
    let temp = TempDir::new("export_config");
    let dir = temp.0.to_string_lossy().replace('\\', "/");
    let text = format!("cat_music_patterns_dir = '{dir}'\n[plugins.Floe]\n");
    assert_eq!(
        checkout_dir(&text, Path::new("config.toml")).unwrap(),
        PathBuf::from(dir)
    );
}

#[test]
fn default_config_block_example_becomes_the_key_when_uncommented() {
    let block = default_config_block();
    let uncommented: String = block
        .lines()
        .filter(|line| line.starts_with("# ") && line.contains(" = "))
        .map(|line| line.trim_start_matches("# "))
        .collect();
    let table: toml::Table = toml::from_str(&uncommented).unwrap();
    assert_eq!(table[CONFIG_KEY].as_str(), Some("c:/cat-music-patterns"));
}
