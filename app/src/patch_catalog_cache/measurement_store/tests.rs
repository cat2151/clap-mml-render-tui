use super::*;

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Self(std::env::temp_dir().join(format!(
            "cmrt_measurement_store_{label}_{}_{suffix}",
            std::process::id()
        )))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn load(ms: u64) -> LoadTimes {
    LoadTimes {
        second_load_ms: Some(ms),
        ..LoadTimes::default()
    }
}

fn failed_cc1(version: &str) -> Observation {
    Observation::MeasurementFailed {
        routing_unresolved: "r".into(),
        plugin_version: Some(version.into()),
        error: "e".into(),
    }
}

fn json<T: Serialize>(value: &T) -> serde_json::Value {
    serde_json::to_value(value).unwrap()
}

#[test]
fn every_kind_reads_back_what_was_appended_across_reopening() {
    let dir = TempDir::new("roundtrip");
    let a = Key::new("com.u-he.Zebra", "Zebra/A");
    let b = Key::new("com.u-he.Zebra", "Zebra/B");
    let kit = DrumKitAssignment {
        drum_kit: true,
        drum_kit_notes: Some(vec![36, 38]),
        drum_kit_note_names: vec![(36, "Kick".into())],
        drum_kit_one_shot_notes: vec![38],
    };
    let cc1 = Key::with_plugin_version("org.surge", "Surge/A", "1.3.4");

    Appender::<Load>::open(&dir.0)
        .unwrap()
        .append(&a, &load(9))
        .unwrap();
    Appender::<Load>::open(&dir.0)
        .unwrap()
        .append(&b, &load(12))
        .unwrap();
    let mut sfz = Appender::<Sfz>::open(&dir.0).unwrap();
    sfz.append(&a, &Some(SfzWeight { files: 3, bytes: 7 }))
        .unwrap();
    sfz.append(&b, &None).unwrap();
    Appender::<DrumKit>::open(&dir.0)
        .unwrap()
        .append(&a, &kit)
        .unwrap();
    Appender::<Cc1>::open(&dir.0)
        .unwrap()
        .append(&cc1, &failed_cc1("1.3.4"))
        .unwrap();

    let loads = read::<Load>(&dir.0);
    assert_eq!(loads.len(), 2);
    assert_eq!(loads[&a], load(9));
    assert_eq!(loads[&b], load(12));
    let sfz = read::<Sfz>(&dir.0);
    assert_eq!(sfz[&a], Some(SfzWeight { files: 3, bytes: 7 }));
    assert_eq!(sfz[&b], None);
    assert_eq!(read::<DrumKit>(&dir.0)[&a], kit);
    assert_eq!(json(&read::<Cc1>(&dir.0)[&cc1]), json(&failed_cc1("1.3.4")));
}

#[test]
fn the_later_line_wins_for_the_same_key() {
    let dir = TempDir::new("later");
    let key = Key::new("p", "P/A");
    let mut appender = Appender::<Load>::open(&dir.0).unwrap();
    appender.append(&key, &load(9)).unwrap();
    appender.append(&key, &load(30)).unwrap();

    assert_eq!(read::<Load>(&dir.0)[&key], load(30));
}

#[test]
fn a_half_written_last_line_is_skipped() {
    let dir = TempDir::new("torn");
    let key = Key::new("p", "P/A");
    Appender::<Load>::open(&dir.0)
        .unwrap()
        .append(&key, &load(9))
        .unwrap();
    OpenOptions::new()
        .append(true)
        .open(path::<Load>(&dir.0))
        .unwrap()
        .write_all(br#"{"plugin_id":"p","display":"P/B","value":{"second_lo"#)
        .unwrap();

    let loads = read::<Load>(&dir.0);
    assert_eq!(loads.keys().collect::<Vec<_>>(), vec![&key]);
}

#[test]
fn cc1_is_not_found_under_another_plugin_version() {
    let dir = TempDir::new("version");
    Appender::<Cc1>::open(&dir.0)
        .unwrap()
        .append(
            &Key::with_plugin_version("p", "P/A", "1.0"),
            &failed_cc1("1.0"),
        )
        .unwrap();

    let cc1 = read::<Cc1>(&dir.0);
    assert!(cc1.contains_key(&Key::with_plugin_version("p", "P/A", "1.0")));
    assert!(!cc1.contains_key(&Key::with_plugin_version("p", "P/A", "1.1")));
    assert!(!cc1.contains_key(&Key::new("p", "P/A")));
}

#[test]
fn a_key_that_does_not_fit_the_kind_is_refused_and_skipped() {
    let dir = TempDir::new("fits");
    assert!(Appender::<Cc1>::open(&dir.0)
        .unwrap()
        .append(&Key::new("p", "P/A"), &failed_cc1("1.0"))
        .is_err());
    assert!(Appender::<Load>::open(&dir.0)
        .unwrap()
        .append(&Key::with_plugin_version("p", "P/A", "1.0"), &load(9))
        .is_err());
    fs::write(
        path::<Load>(&dir.0),
        "{\"plugin_id\":\"p\",\"display\":\"P/A\",\"plugin_version\":\"1.0\",\"value\":{\"second_load_ms\":9,\"first_load_error\":null,\"second_load_error\":null}}\n",
    )
    .unwrap();

    assert!(read::<Load>(&dir.0).is_empty());
}

#[test]
fn the_store_sits_beside_the_catalog_dir_not_inside_it() {
    let catalog_dir = crate::patch_catalog_cache::cache_file_path()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let store = dir().unwrap();

    assert_eq!(store.parent(), catalog_dir.parent());
    assert_ne!(store, catalog_dir);
}

#[test]
fn a_missing_file_reads_as_empty() {
    let dir = TempDir::new("missing");
    assert!(read::<Load>(&dir.0).is_empty());
    assert!(read::<Cc1>(&dir.0).is_empty());
}

#[test]
fn a_line_is_one_flat_json_object() {
    let dir = TempDir::new("shape");
    Appender::<Sfz>::open(&dir.0)
        .unwrap()
        .append(
            &Key::new("p", "P/A.sfz"),
            &Some(SfzWeight { files: 1, bytes: 2 }),
        )
        .unwrap();

    assert_eq!(
        fs::read_to_string(path::<Sfz>(&dir.0)).unwrap(),
        "{\"plugin_id\":\"p\",\"display\":\"P/A.sfz\",\"value\":{\"files\":1,\"bytes\":2}}\n"
    );
}

/// 実機の置き場の全行が、種類ごとの鍵と値の型で読めるか（他の道具で書いた行の形を確かめる）。
#[test]
#[ignore = "real measurement dir is required: set CMRT_TEST_MEASUREMENTS_DIR"]
fn installed_measurements_read_every_line() {
    let dir = PathBuf::from(std::env::var_os("CMRT_TEST_MEASUREMENTS_DIR").unwrap());
    fn check<K: Kind>(dir: &Path) {
        let lines = fs::read_to_string(path::<K>(dir)).unwrap().lines().count();
        let read = read::<K>(dir).len();
        println!("{}: lines={lines} read={read}", K::FILE_NAME);
        assert_eq!(read, lines, "{}", K::FILE_NAME);
    }
    check::<Load>(&dir);
    check::<Sfz>(&dir);
    check::<DrumKit>(&dir);
    check::<Cc1>(&dir);
}
