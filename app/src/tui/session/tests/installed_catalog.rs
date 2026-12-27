use cmrt_patches::PatchRole;

use super::*;

/// 起動時と同じ worker で実 catalog を読み、単音と分かっている音色が chord に残らないこと。
/// 判定表の控えが無い状態から始めるので、取得を待てなければ Surge XT の単音が残って落ちる。
#[test]
#[ignore = "real catalog cache is required: set CMRT_TEST_CATALOG_CACHE. 音高追従表の取得で通信する"]
fn the_startup_loader_leaves_no_mono_patch_of_the_installed_catalog_in_chord() {
    let Ok(cache) = std::env::var("CMRT_TEST_CATALOG_CACHE") else {
        eprintln!("skip: CMRT_TEST_CATALOG_CACHE is not set");
        return;
    };
    let cache = std::path::Path::new(&cache);
    let voicing_source = |file: &str| {
        let path = cache.ancestors().nth(3).unwrap().join("voicing").join(file);
        assert!(path.is_file(), "{}", path.display());
        path.to_string_lossy().into_owned()
    };
    // worker は別 thread なので、thread ごとの差し替えでなく process 共通のテスト用 dir を使う。
    let destination = crate::patch_catalog_cache::cache_file_path().unwrap();
    std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
    std::fs::copy(cache, &destination).unwrap();
    let cfg = Config {
        voicing_shared_source: voicing_source("shared.json"),
        voicing_override_source: voicing_source("override.json"),
        ..crate::tui::tests::test_config()
    };

    let started = std::time::Instant::now();
    let voicing_sources = crate::voicing_sources::VoicingSourceRefresh::spawn(&cfg);
    let state = spawn_patch_loader(
        Arc::new(cfg),
        CatalogVoicings::default(),
        EffectPlugins::none(),
        voicing_sources,
    );
    let snapshot = loop {
        match &*state.lock().unwrap() {
            PatchLoadState::Ready(snapshot) => break Arc::clone(snapshot),
            PatchLoadState::Err(error) => panic!("{error}"),
            PatchLoadState::Loading => {}
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(60));
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    eprintln!("ready: {} ms", started.elapsed().as_millis());
    std::fs::remove_file(&destination).ok();

    let displays: Vec<&str> = snapshot
        .known_mono()
        .keys()
        .map(|&index| snapshot.audio_patches()[index].reference.display.as_str())
        .collect();
    assert!(displays
        .iter()
        .any(|display| display.ends_with("Strings/Solo Violin.fxp")));
    let roles = snapshot.patch_roles();
    let left: Vec<&&str> = displays
        .iter()
        .filter(|display| roles.role_of(display) == Some(PatchRole::Chord))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(
        roles.role_of("patches_3rdparty/John Valentine/Strings/Solo Violin.fxp"),
        Some(PatchRole::Lead)
    );
}
