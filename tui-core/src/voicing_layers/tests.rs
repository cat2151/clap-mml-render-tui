use super::*;

fn temp_config_dir(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cmrt-voicing-layers-{label}-{}",
        std::process::id()
    ));
    fs::create_dir_all(dir.join("voicing")).unwrap();
    dir
}

#[test]
fn persisted_tables_are_read_and_the_override_wins() {
    let dir = temp_config_dir("read");
    fs::write(
        dir.join(SHARED_RELATIVE_PATH),
        r#"{"entries":{"Leads/A.fxp":"mono","Leads/B.fxp":"mono"}}"#,
    )
    .unwrap();
    fs::write(
        dir.join(OVERRIDE_RELATIVE_PATH),
        r#"{"entries":{"leads/b.fxp":"poly"}}"#,
    )
    .unwrap();

    let (layers, errors) = VoicingLayers::load_persisted(&dir);

    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(layers.published("leads/a.fxp"), Some(PatchVoicing::Mono));
    assert_eq!(layers.published("Leads/B.fxp"), Some(PatchVoicing::Poly));
    assert_eq!(layers.published("Leads/C.fxp"), None);
    fs::remove_dir_all(dir).ok();
}

#[test]
fn a_missing_table_is_silent_and_a_broken_one_reports_why() {
    let dir = temp_config_dir("broken");
    fs::write(dir.join(OVERRIDE_RELATIVE_PATH), "not json").unwrap();

    let (layers, errors) = VoicingLayers::load_persisted(&dir);

    assert_eq!(layers, VoicingLayers::default());
    assert_eq!(errors.len(), 1, "{errors:?}");
    fs::remove_dir_all(dir).ok();
}
