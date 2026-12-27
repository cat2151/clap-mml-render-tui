use super::*;

/// 足した正規表現を共有の snapshot へ反映しないと、開き直した selector と他の画面が
/// 足す前の分類のまま残る。
#[test]
fn a_role_pattern_added_in_the_selector_reaches_the_shared_catalog() {
    let tmp =
        std::env::temp_dir().join(format!("cmrt_notepad_role_pattern_{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let _env_guard = cmrt_history::test_support::set_local_dir_envs(&tmp);
    let mut app = NotepadScreen::new_for_test(test_config());
    open_tones(&mut app, 3, "Tone 00");

    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "tone 01");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('a'));

    let presets = cmrt_history::load_mml_patch_filter_presets();
    assert_eq!(presets.len(), 1, "{presets:?}");
    let state = app.patch_load_state.lock().unwrap();
    let PatchLoadState::Ready(snapshot) = &*state else {
        panic!("catalog is not ready");
    };
    assert_eq!(snapshot.role_presets(), presets);
    drop(state);
    std::fs::remove_dir_all(&tmp).ok();
}
