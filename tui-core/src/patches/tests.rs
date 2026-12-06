use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn collect_patch_pairs_combines_factory_and_thirdparty_using_common_base() {
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "cmrt_collect_patch_pairs_{}_{suffix}",
        std::process::id()
    ));
    let factory = root.join("patches_factory");
    let thirdparty = root.join("patches_3rdparty");
    std::fs::create_dir_all(factory.join("Pads")).unwrap();
    std::fs::create_dir_all(thirdparty.join("Leads")).unwrap();
    std::fs::write(factory.join("Pads").join("Factory Pad.fxp"), b"dummy").unwrap();
    std::fs::write(thirdparty.join("Leads").join("Third Lead.fxp"), b"dummy").unwrap();

    let cfg = Config {
        plugin_path: String::new(),
        input_midi: String::new(),
        output_midi: String::new(),
        output_wav: String::new(),
        sample_rate: 44_100.0,
        buffer_size: 512,
        patches_dirs: Some(vec![
            factory.to_string_lossy().into_owned(),
            thirdparty.to_string_lossy().into_owned(),
        ]),
        loop_dirs: Vec::new(),
        loop_categories: cmrt_runtime::default_loop_categories(),
        offline_render_server_workers: cmrt_runtime::DEFAULT_OFFLINE_RENDER_SERVER_WORKERS,
        offline_render_server_port: cmrt_runtime::DEFAULT_OFFLINE_RENDER_SERVER_PORT,
        offline_render_server_command: String::new(),
        realtime_audio_backend: cmrt_runtime::RealtimeAudioBackend::CachePlayer,
        realtime_play_server_port: cmrt_runtime::DEFAULT_REALTIME_PLAY_SERVER_PORT,
        realtime_play_server_prewarm: false,
        autoplay_on_startup: true,
        voicing_shared_source: String::new(),
        voicing_override_source: String::new(),
        chord_progression_source: String::new(),
        ..Default::default()
    };

    let pairs = collect_patch_pairs(&cfg).unwrap();

    assert!(pairs.contains(&(
        "patches_factory/Pads/Factory Pad.fxp".to_string(),
        "patches_factory/pads/factory pad.fxp".to_string()
    )));
    assert!(pairs.contains(&(
        "patches_3rdparty/Leads/Third Lead.fxp".to_string(),
        "patches_3rdparty/leads/third lead.fxp".to_string()
    )));

    std::fs::remove_dir_all(root).ok();
}

#[test]
fn collect_patch_pairs_sorts_display_names_naturally() {
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "cmrt_collect_patch_pairs_natural_{}_{suffix}",
        std::process::id()
    ));
    let factory = root.join("patches_factory");
    let pads = factory.join("Pads");
    std::fs::create_dir_all(&pads).unwrap();
    std::fs::write(pads.join("Pad 11.fxp"), b"dummy").unwrap();
    std::fs::write(pads.join("Pad 2.fxp"), b"dummy").unwrap();
    std::fs::write(pads.join("Pad 1.fxp"), b"dummy").unwrap();

    let cfg = Config {
        plugin_path: String::new(),
        input_midi: String::new(),
        output_midi: String::new(),
        output_wav: String::new(),
        sample_rate: 44_100.0,
        buffer_size: 512,
        patches_dirs: Some(vec![factory.to_string_lossy().into_owned()]),
        loop_dirs: Vec::new(),
        loop_categories: cmrt_runtime::default_loop_categories(),
        offline_render_server_workers: cmrt_runtime::DEFAULT_OFFLINE_RENDER_SERVER_WORKERS,
        offline_render_server_port: cmrt_runtime::DEFAULT_OFFLINE_RENDER_SERVER_PORT,
        offline_render_server_command: String::new(),
        realtime_audio_backend: cmrt_runtime::RealtimeAudioBackend::CachePlayer,
        realtime_play_server_port: cmrt_runtime::DEFAULT_REALTIME_PLAY_SERVER_PORT,
        realtime_play_server_prewarm: false,
        autoplay_on_startup: true,
        voicing_shared_source: String::new(),
        voicing_override_source: String::new(),
        chord_progression_source: String::new(),
        ..Default::default()
    };

    let pairs = collect_patch_pairs(&cfg).unwrap();

    assert_eq!(
        pairs
            .into_iter()
            .map(|(display, _)| display)
            .collect::<Vec<_>>(),
        vec![
            "Pads/Pad 1.fxp".to_string(),
            "Pads/Pad 2.fxp".to_string(),
            "Pads/Pad 11.fxp".to_string(),
        ]
    );

    std::fs::remove_dir_all(root).ok();
}

#[test]
fn filter_patches_by_display_path_matches_every_term_case_insensitively() {
    let all = vec![
        (
            "patches_factory/Pads/Warm Pad.fxp".to_string(),
            "patches_factory/pads/warm pad.fxp".to_string(),
        ),
        (
            "patches_factory/Leads/Warm Lead.fxp".to_string(),
            "patches_factory/leads/warm lead.fxp".to_string(),
        ),
    ];

    assert_eq!(
        filter_patches_by_display_path(&all, "WARM pad"),
        vec!["patches_factory/Pads/Warm Pad.fxp".to_string()]
    );
    assert_eq!(filter_patches_by_display_path(&all, "   ").len(), 2);
}

#[test]
fn display_path_filter_searches_category_vendor_and_patch_name() {
    let all = vec![
        (
            "patches_factory/Instrument/Soft Strum.fxp".to_string(),
            "patches_factory/instrument/soft strum.fxp".to_string(),
        ),
        (
            "patches_3rdparty/Acme/Guitars/Plain Voice.fxp".to_string(),
            "patches_3rdparty/acme/guitars/plain voice.fxp".to_string(),
        ),
    ];

    assert_eq!(
        filter_patches_by_display_path(&all, "instrument"),
        vec!["patches_factory/Instrument/Soft Strum.fxp".to_string()]
    );
    assert_eq!(
        filter_patches_by_display_path(&all, "acme"),
        vec!["patches_3rdparty/Acme/Guitars/Plain Voice.fxp".to_string()]
    );
    assert_eq!(
        filter_patches_by_display_path(&all, "strum"),
        vec!["patches_factory/Instrument/Soft Strum.fxp".to_string()]
    );
}

#[test]
fn filter_items_matches_every_term_case_insensitively() {
    let items = vec!["Warm Pad".to_string(), "Warm Lead".to_string()];

    assert_eq!(
        filter_items(&items, "warm LEAD"),
        vec!["Warm Lead".to_string()]
    );
    assert_eq!(filter_items(&items, ""), items);
}

/// 基点の違うプラグインを連結しても、display は「そのプラグインだけを相対化したとき」と
/// ビット単位で同じになる。display 文字列は永続 ID なので、カタログにプラグインが
/// 増えても既存の音色の指し先が変わってはいけない（`docs/adr/0006-per-profile-relative-base.md`）。
///
/// 連結の規則は、開発機のインストール状況に左右されないよう `catalog_plugins` を
/// 通さずにここで直接確かめる。
#[test]
fn extending_with_two_plugins_keeps_each_display_relative_to_its_own_base() {
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "cmrt_patch_dir_groups_{}_{suffix}",
        std::process::id()
    ));
    let surge = root.join("surge-data").join("patches_factory");
    let cartridges = root.join("elsewhere").join("Cartridges");
    std::fs::create_dir_all(surge.join("Pads")).unwrap();
    std::fs::create_dir_all(&cartridges).unwrap();
    std::fs::write(surge.join("Pads").join("Factory Pad.fxp"), b"dummy").unwrap();
    std::fs::write(cartridges.join("Only Voice.fxp"), b"dummy").unwrap();

    let catalog = vec![
        catalog_plugin(
            root.join("surge-data").to_string_lossy().into_owned(),
            surge.to_string_lossy().into_owned(),
        ),
        catalog_plugin(
            cartridges.to_string_lossy().into_owned(),
            cartridges.to_string_lossy().into_owned(),
        ),
    ];

    let pairs = collect_patch_pairs_from_catalog(&catalog).unwrap();

    assert_eq!(
        pairs
            .into_iter()
            .map(|(display, _)| display)
            .collect::<Vec<_>>(),
        vec![
            "Only Voice.fxp".to_string(),
            "patches_factory/Pads/Factory Pad.fxp".to_string(),
        ]
    );

    std::fs::remove_dir_all(root).ok();
}

#[test]
fn adapter_resolved_paths_are_used_without_rescanning_vendor_files() {
    let root = std::env::temp_dir().join(format!("cmrt_sfz_overlap_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let bank = root.join("Bank");
    std::fs::create_dir_all(&bank).unwrap();
    std::fs::write(bank.join("Piano.sfz"), b"<region>").unwrap();
    std::fs::write(bank.join("Not Sforzando.fxp"), b"state").unwrap();
    let piano = bank.join("Piano.sfz");
    let plugin = CatalogPlugin {
        name: "adapter fixture".to_string(),
        plugin_path: "adapter.clap".to_string(),
        plugin_id: Some("org.example.adapter".to_string()),
        base: PatchBase::Shared(root.to_string_lossy().into_owned()),
        dirs: vec![
            root.to_string_lossy().into_owned(),
            bank.to_string_lossy().into_owned(),
        ],
        resolved_patches: Some(vec![piano]),
        source_notices: Vec::new(),
    };
    let pairs = collect_patch_pairs_from_catalog(std::slice::from_ref(&plugin)).unwrap();

    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].0, "Bank/Piano.sfz");
    let _ = std::fs::remove_dir_all(root);
}

/// 置き場どうしに共通の親が無い（別ドライブ相当）ときも、display は置き場のラベルで始まり、
/// フォルダ名には依存しない。
#[test]
fn per_root_display_starts_with_each_root_label() {
    let root = std::env::temp_dir().join(format!("cmrt_per_root_display_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let user_bank = root.join("drive_a").join("samples");
    let installed = root.join("drive_b").join("Plogue").join("FreeSoundsDir");
    std::fs::create_dir_all(user_bank.join("VSCO")).unwrap();
    std::fs::create_dir_all(installed.join("Programs")).unwrap();
    std::fs::write(user_bank.join("VSCO").join("Harp.sfz"), b"<region>").unwrap();
    std::fs::write(installed.join("Programs").join("Piano.sfz"), b"<region>").unwrap();
    let dirs: Vec<String> = [&user_bank, &installed]
        .iter()
        .map(|dir| {
            std::fs::canonicalize(dir)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let harp = std::fs::canonicalize(user_bank.join("VSCO").join("Harp.sfz")).unwrap();
    let piano = std::fs::canonicalize(installed.join("Programs").join("Piano.sfz")).unwrap();
    let plugin = CatalogPlugin {
        name: "per-root fixture".to_string(),
        plugin_path: "adapter.clap".to_string(),
        plugin_id: Some("org.example.adapter".to_string()),
        base: PatchBase::per_root(
            ["sfz", "Free Sounds"]
                .iter()
                .zip(&dirs)
                .map(|(label, dir)| cmrt_runtime::PatchRoot {
                    label: label.to_string(),
                    dir: dir.clone(),
                })
                .collect(),
        ),
        dirs,
        resolved_patches: Some(vec![harp.clone(), piano.clone()]),
        source_notices: Vec::new(),
    };

    let displays: Vec<String> = collect_patch_pairs_from_catalog(std::slice::from_ref(&plugin))
        .unwrap()
        .into_iter()
        .map(|(display, _)| display)
        .collect();
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(
        displays,
        vec![
            "Free Sounds/Programs/Piano.sfz".to_string(),
            "sfz/VSCO/Harp.sfz".to_string(),
        ]
    );
    assert_eq!(plugin.base.resolve(&displays[0]), piano.to_string_lossy());
    assert_eq!(plugin.base.resolve(&displays[1]), harp.to_string_lossy());
}

/// `.h2p` を共有する TyrellN6 と Zebralette3 は、Zebralette3 側の表示名にだけ `:z` が付き、
/// その表示名で引くと Zebralette3 へ、タグの無い表示名は TyrellN6 へ routing される。
#[test]
fn a_zebralette3_patch_is_listed_with_its_tag_and_routes_to_zebralette3() {
    let root = std::env::temp_dir().join(format!("cmrt_h2p_tags_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let n6 = root.join("TyrellN6");
    let z3 = root.join("Zebralette3");
    std::fs::create_dir_all(n6.join("01 Basses")).unwrap();
    std::fs::create_dir_all(z3.join("1 Poly Keys")).unwrap();
    std::fs::write(n6.join("01 Basses").join("Abgrund.h2p"), b"#AM=TyrellN6\n").unwrap();
    std::fs::write(
        z3.join("1 Poly Keys").join("Keys.H2P"),
        b"#AM=Zebralette3\n",
    )
    .unwrap();
    let plugin = |name: &str, id: &str, dir: &std::path::Path| CatalogPlugin {
        name: name.to_string(),
        plugin_path: format!("{name}.clap"),
        plugin_id: Some(id.to_string()),
        base: PatchBase::Shared(dir.to_string_lossy().into_owned()),
        dirs: vec![dir.to_string_lossy().into_owned()],
        resolved_patches: None,
        source_notices: Vec::new(),
    };
    let catalog = vec![
        plugin("TyrellN6", "com.u-he.TyrellN6", &n6),
        plugin("Zebralette3", "com.u-he.Zebralette3", &z3),
    ];

    let displays: Vec<String> = collect_patch_pairs_from_catalog(&catalog)
        .unwrap()
        .into_iter()
        .map(|(display, _)| display)
        .collect();
    let _ = std::fs::remove_dir_all(&root);

    assert_eq!(
        displays,
        vec![
            "1 Poly Keys/Keys.H2P:z".to_string(),
            "01 Basses/Abgrund.h2p".to_string(),
        ]
    );
    let plugins = crate::patch_plugins::PatchPlugins::from_catalog(catalog);
    assert_eq!(plugins.index_for_patch("1 Poly Keys/Keys.H2P:z"), Ok(1));
    assert_eq!(plugins.index_for_patch("01 Basses/Abgrund.h2p"), Ok(0));
    assert_eq!(
        cmrt_core::wire_from_display(&displays[0]),
        "1 Poly Keys/Keys.H2P:z"
    );
}

fn catalog_plugin(base: String, dir: String) -> CatalogPlugin {
    CatalogPlugin {
        name: "test".to_string(),
        plugin_path: String::new(),
        plugin_id: None,
        base: PatchBase::Shared(base),
        dirs: vec![dir],
        resolved_patches: None,
        source_notices: Vec::new(),
    }
}

#[test]
fn catalog_scan_announces_its_source_before_a_directory_error() {
    let missing = std::env::temp_dir()
        .join(format!("cmrt_missing_catalog_{}", std::process::id()))
        .join("does-not-exist");
    let dir = missing.to_string_lossy().into_owned();
    let plugin = catalog_plugin(dir.clone(), dir.clone());
    let mut announced = Vec::new();

    let result = collect_patch_listing_from_catalog_with_progress(
        std::slice::from_ref(&plugin),
        |plugin, source| announced.push((plugin.name.clone(), source.map(str::to_string))),
    );

    assert!(result.is_err());
    assert_eq!(announced, vec![(plugin.name, Some(dir))]);
}

#[test]
fn patch_stem_drops_only_known_patch_file_extensions() {
    assert_eq!(
        patch_stem("patches_3rdparty/Dan Maurer/Winds/Reed To Pipe Morph.fxp"),
        "Reed To Pipe Morph"
    );
    assert_eq!(patch_stem("OR Organ Rotary 2.vvp"), "OR Organ Rotary 2");
    assert_eq!(
        patch_stem("sfz/Virtual-Playing-Orchestra3/Brass/trombone-SOLO.sfz"),
        "trombone-SOLO"
    );
    assert_eq!(
        patch_stem("TableWarp2/Presets/com.Plogue.Aria/Keys/Airy Bells.ariax"),
        "Airy Bells"
    );
    assert_eq!(patch_stem("Keys/Airy Bells.ARIAX"), "Airy Bells");
    assert_eq!(patch_stem("Bass/Bass 1.sxsnp"), "Bass 1");
    assert_eq!(patch_stem("01 Basses/Abgrund.h2p"), "Abgrund");
    // Dexed のカートリッジ内音色は拡張子を持たない。ドットを含む名前を欠けさせないこと。
    assert_eq!(
        patch_stem("SynprezFM/SynprezFM_22.syx/05 SampleSqr2"),
        "05 SampleSqr2"
    );
    assert_eq!(
        patch_stem("SynprezFM/SynprezFM_01.syx/05 T.BL-EXPA"),
        "05 T.BL-EXPA"
    );
}
