use super::*;

#[test]
fn files_carry_no_paths_but_keep_measurements() {
    let temp = TempDir::new("portable");
    let mut catalog = catalog(&[
        (surge(), "patches_factory/Leads/Factory Lead.fxp"),
        (sforzando(), "Free Sounds/Drums/kit.sfz"),
    ]);
    let kit = &mut catalog.patches[1].measurement;
    kit.first_load_error = Some("C:/patches/broken.wav が読めません".to_string());
    kit.second_load_error = Some("C:/patches/broken.wav が読めません".to_string());
    kit.sfz_sample_files = Some(3);
    kit.sfz_sample_bytes = Some(1234);
    kit.drum_kit = true;
    kit.drum_kit_notes = Some(vec![36, 38]);
    kit.drum_kit_note_names = vec![(36, "kick".to_string())];
    kit.drum_kit_one_shot_notes = vec![36];
    let fx = effects(&[("Some Effect", "example.some-effect", &["a.preset"])]);

    write(&temp.portable(), &catalog, &cc1_for(&catalog), &fx, None).unwrap();

    for relative in files_under(&temp.portable()) {
        let text = fs::read_to_string(temp.portable().join(&relative)).unwrap();
        assert!(!text.contains("C:/"), "{relative}: {text}");
        for field in ["plugin_path", "dirs", "base", "source_notices"] {
            assert!(
                !text.contains(&format!("\"{field}\"")),
                "{relative}: {field}"
            );
        }
    }
    let kit = read(&temp.portable().join("sfz").join("Free Sounds.json"));
    assert_eq!(
        kit["plugin"]["plugin_id"],
        cmrt_runtime::SFORZANDO_PLUGIN_ID
    );
    let row = &kit["patches"][0];
    assert_eq!(row["second_load_ms"], 1);
    assert_eq!(row["first_load_error"], "broken.wav が読めません");
    assert_eq!(row["sfz_sample_bytes"], 1234);
    assert_eq!(row["sfz_sample_files"], 3);
    assert_eq!(row["drum_kit"], true);
    assert_eq!(row["drum_kit_notes"], serde_json::json!([36, 38]));
    assert_eq!(
        row["drum_kit_note_names"],
        serde_json::json!([[36, "kick"]])
    );
    assert_eq!(row["drum_kit_one_shot_notes"], serde_json::json!([36]));
    let read_back: CachedPatch = serde_json::from_value(row.clone()).unwrap();
    assert_eq!(read_back.audio, catalog.patches[1].audio);
    assert_eq!(read_back.measurement.second_load_ms, Some(1));
    assert_eq!(read_back.measurement.drum_kit_notes, Some(vec![36, 38]));
}

#[test]
fn cc1_text_paths_become_relative_to_the_display_base() {
    let temp = TempDir::new("cc1_relative");
    let mut per_root = sforzando();
    // フォルダ名とラベルが違っても、display と同じラベル始まりの表記になる。
    per_root.base = cmrt_runtime::PatchBase::PerRoot(vec![cmrt_runtime::PatchRoot {
        label: "Free Sounds".to_string(),
        dir: r"D:\libs\FreeSoundsDir".to_string(),
    }]);
    let catalog = catalog(&[
        (surge(), "patches_3rdparty/Luna/Pads/Luna Pad.fxp"),
        (per_root, "Free Sounds/Piano/piano.sfz"),
    ]);
    let failed = |error: &str| Observation::MeasurementFailed {
        routing_unresolved: error.to_string(),
        plugin_version: None,
        error: error.to_string(),
    };
    let cc1 = Cc1Cache {
        format_version: CC1_FORMAT_VERSION,
        records: vec![
            Record::new(
                catalog.patches[0].audio.reference.clone(),
                failed(r"C:\patches\patches_3rdparty\Luna\Pads\Luna Pad.fxp: broken"),
            ),
            Record::new(
                catalog.patches[1].audio.reference.clone(),
                failed("D:/libs/FreeSoundsDir/Piano/piano.sfz: broken"),
            ),
        ],
    };

    write(
        &temp.portable(),
        &catalog,
        &cc1,
        &AudioEffectCatalog::default(),
        None,
    )
    .unwrap();

    let surge = read(
        &temp
            .portable()
            .join("instrument")
            .join("Surge XT")
            .join("bundled.json"),
    );
    assert_eq!(
        surge["patches"][0]["cc1"]["observation"]["error"],
        r"patches_3rdparty\Luna\Pads\Luna Pad.fxp: broken"
    );
    let sfz = read(&temp.portable().join("sfz").join("Free Sounds.json"));
    assert_eq!(
        sfz["patches"][0]["cc1"]["observation"]["routing_unresolved"],
        "Free Sounds/Piano/piano.sfz: broken"
    );
}

#[test]
fn absolute_display_is_refused() {
    let temp = TempDir::new("absolute_display");
    let mut unrooted = plugin("Unrooted", "example.unrooted");
    unrooted.base = cmrt_runtime::PatchBase::None;
    let catalog = catalog(&[(unrooted, "C:/somewhere/a.preset")]);

    let error = write(
        &temp.portable(),
        &catalog,
        &cc1_for(&catalog),
        &AudioEffectCatalog::default(),
        None,
    )
    .unwrap_err();

    assert!(error.to_string().contains("Unrooted"), "{error:#}");
}

#[test]
fn plugin_without_plugin_id_is_refused() {
    let temp = TempDir::new("no_plugin_id");
    let mut unnamed = plugin("Unnamed", "unused");
    unnamed.plugin_id = None;
    let catalog = catalog(&[(unnamed, "a.preset")]);

    let error = write(
        &temp.portable(),
        &catalog,
        &cc1_for(&catalog),
        &AudioEffectCatalog::default(),
        None,
    )
    .unwrap_err();

    assert!(error.to_string().contains("Unnamed"), "{error:#}");
}

#[test]
fn surge_fx_layouts_are_carried_at_the_portable_root_as_is() {
    let temp = TempDir::new("surge_fx_layouts");
    let catalog = catalog(&[(surge(), "patches_factory/Leads/Factory Lead.fxp")]);
    let layouts = b"{\"layouts\":[]}".to_vec();

    write(
        &temp.portable(),
        &catalog,
        &cc1_for(&catalog),
        &AudioEffectCatalog::default(),
        Some(layouts.clone()),
    )
    .unwrap();

    assert_eq!(
        fs::read(temp.portable().join(SURGE_FX_LAYOUTS_FILE)).unwrap(),
        layouts
    );
}
