use super::*;

#[test]
fn every_catalog_row_lands_in_exactly_one_file() {
    let temp = TempDir::new("partition");
    let catalog = mixed_catalog();
    let cc1 = cc1_for(&catalog);

    write(
        &temp.portable(),
        &catalog,
        &cc1,
        &AudioEffectCatalog::default(),
        None,
    )
    .unwrap();

    let mut written = Vec::new();
    for relative in files_under(&temp.portable()) {
        written.extend(displays(&read(&temp.portable().join(relative)), "patches"));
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
fn bundled_and_manually_installed_follow_preset_origin_and_keep_cc1() {
    let temp = TempDir::new("origin");
    let catalog = mixed_catalog();
    let cc1 = cc1_for(&catalog);

    write(
        &temp.portable(),
        &catalog,
        &cc1,
        &AudioEffectCatalog::default(),
        None,
    )
    .unwrap();

    let surge_dir = temp.portable().join("instrument").join("Surge XT");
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
        &temp.portable(),
        &catalog,
        &cc1_for(&catalog),
        &AudioEffectCatalog::default(),
        None,
    )
    .unwrap();

    let floe = temp.portable().join("instrument").join("Floe");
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
        &temp.portable(),
        &catalog,
        &cc1_for(&catalog),
        &AudioEffectCatalog::default(),
        None,
    )
    .unwrap();

    assert!(!temp
        .portable()
        .join("instrument")
        .join("Sforzando")
        .exists());
    let vpo = read(
        &temp
            .portable()
            .join("sfz")
            .join("Virtual-Playing-Orchestra3.json"),
    );
    assert_eq!(vpo["library"], "Virtual-Playing-Orchestra3");
    assert_eq!(vpo["origin"], "sfz-library");
    assert_eq!(displays(&vpo, "patches").len(), 2);
    let free = read(&temp.portable().join("sfz").join("Free Sounds.json"));
    assert_eq!(displays(&free, "patches"), ["Free Sounds/Piano/piano.sfz"]);
    let sfz_files: Vec<String> = files_under(&temp.portable())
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
    write(&temp.portable(), &first, &cc1_for(&first), &fx, None).unwrap();
    assert!(temp.portable().join("instrument").join("Floe").exists());
    assert!(temp.portable().join("effect").join("Old Effect").exists());

    let smaller = catalog(&[(surge(), "patches_factory/Leads/Factory Lead.fxp")]);
    write(
        &temp.portable(),
        &smaller,
        &cc1_for(&smaller),
        &AudioEffectCatalog::default(),
        None,
    )
    .unwrap();

    assert_eq!(
        files_under(&temp.portable()),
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
        &temp.portable(),
        &instruments,
        &cc1_for(&instruments),
        &fx,
        None,
    )
    .unwrap();

    let unlisted = temp.portable().join("effect").join("Unlisted Effect");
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
    let surge_fx = temp.portable().join("effect").join("Surge XT Effects");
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
