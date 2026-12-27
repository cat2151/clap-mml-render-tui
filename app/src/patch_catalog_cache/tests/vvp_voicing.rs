use super::*;

#[test]
fn vvp_voicing_round_trips_without_reading_the_preset() {
    let path = temp_path("vvp_round_trip");
    let metadata_plugin = catalog_metadata_plugin();
    let cache = CacheFile {
        format_version: CACHE_FORMAT_VERSION,
        patches: vec![cached_patch_for(&metadata_plugin, "PD Wide.vvp", 12)],
        plugins: vec![metadata_plugin],
        patch_voicings: BTreeMap::from([(
            "PD Wide.vvp".to_string(),
            cmrt_realtime_play::PatchVoicing::Poly,
        )]),
        catalog_notes: Vec::new(),
    };
    write_cache(&path, &cache).unwrap();

    let (_, voicings) = load_from(&path).unwrap().into_parts();

    assert_eq!(
        voicings.get("PD Wide.vvp"),
        Some(&cmrt_realtime_play::PatchVoicing::Poly)
    );
    let _ = fs::remove_file(path);
}

#[test]
fn vvp_patch_without_persisted_voicing_is_rejected() {
    let path = temp_path("missing_vvp_voicing");
    let metadata_plugin = catalog_metadata_plugin();
    let cache = CacheFile {
        format_version: CACHE_FORMAT_VERSION,
        patches: vec![cached_patch_for(&metadata_plugin, "PD Wide.vvp", 12)],
        plugins: vec![metadata_plugin],
        patch_voicings: BTreeMap::new(),
        catalog_notes: Vec::new(),
    };
    write_cache(&path, &cache).unwrap();

    let error = load_from(&path).err().unwrap();

    assert!(error.to_string().contains("adapter voicing"));
    let _ = fs::remove_file(path);
}

#[test]
fn cache_build_reads_vvp_poly_mode_once() {
    let root = temp_path("collect_vvp").with_extension("");
    fs::create_dir_all(&root).unwrap();
    fs::write(
        root.join("PD Wide.vvp"),
        br#"<VASTvaporizer2><PARAM id="m_uPolyMode" text="Poly16"/></VASTvaporizer2>"#,
    )
    .unwrap();
    fs::write(
        root.join("LD Mono.vvp"),
        br#"<VASTvaporizer2><PARAM id="m_uPolyMode" text="Mono"/></VASTvaporizer2>"#,
    )
    .unwrap();
    let plugin = CatalogPlugin {
        name: "Vaporizer2".to_string(),
        plugin_path: "VASTvaporizer2.clap".to_string(),
        plugin_id: Some(cmrt_runtime::VAPORIZER2_PLUGIN_ID.to_string()),
        base: cmrt_runtime::PatchBase::Shared(root.to_string_lossy().into_owned()),
        dirs: vec![root.to_string_lossy().into_owned()],
        resolved_patches: None,
        source_notices: Vec::new(),
    };
    let pairs = vec![
        ("PD Wide.vvp".to_string(), "pd wide.vvp".to_string()),
        ("LD Mono.vvp".to_string(), "ld mono.vvp".to_string()),
        ("PD Missing.vvp".to_string(), "pd missing.vvp".to_string()),
    ];

    let plugins = [plugin];
    let patches = describe_patches(&plugins, &pairs).unwrap();
    let voicings = collect_patch_voicings(&plugins, &patches);

    assert_eq!(
        voicings.get("PD Wide.vvp"),
        Some(&cmrt_realtime_play::PatchVoicing::Poly)
    );
    assert_eq!(
        voicings.get("LD Mono.vvp"),
        Some(&cmrt_realtime_play::PatchVoicing::Mono)
    );
    assert_eq!(
        voicings.get("PD Missing.vvp"),
        Some(&cmrt_realtime_play::PatchVoicing::Unknown)
    );
    let _ = fs::remove_dir_all(root);
}
