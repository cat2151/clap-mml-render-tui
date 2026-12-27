use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use cmrt_patches::PatchRole;

use super::*;
use crate::{
    FilterGroup, PatchAuditionContext, PatchAuditionSelect, PatchCatalogSnapshot, PatchSelect,
    PatchSelectOutcome,
};

const MONO: &str = "Theremin.fxp";
const POLY: &str = "Theremin Choir.fxp";

fn entry(display: &str) -> PatchCatalogEntry {
    PatchCatalogEntry::new(
        display.to_string(),
        display.to_lowercase(),
        "Surge XT".to_string(),
        None,
    )
}

fn press(select: &mut PatchAuditionSelect<'_>, code: KeyCode) -> PatchSelectOutcome {
    select.handle_select_key(KeyEvent::new(code, KeyModifiers::NONE))
}

/// Role `role` の `ALL` に並ぶ音色。
fn listed(select: &PatchSelect<'_>, role: PatchRole) -> Vec<String> {
    let group = FilterGroup::ALL
        .iter()
        .position(|group| group.role() == Some(role))
        .unwrap();
    select.role_patches(group)
}

/// Chord の欄で `theremin` を絞り込み、`a` で Chord の正規表現に足す。
fn add_theremin_to_chord(select: &mut PatchAuditionSelect<'_>) {
    press(select, KeyCode::Char('/'));
    for character in "theremin".chars() {
        press(select, KeyCode::Char(character));
    }
    press(select, KeyCode::Enter);
    let outcome = press(select, KeyCode::Char('a'));
    assert!(
        matches!(&outcome, PatchSelectOutcome::SavePresets { presets, .. }
            if presets == &[("chord".to_string(), "theremin".to_string())])
    );
}

#[test]
fn a_chord_pattern_added_in_the_selector_sends_the_mono_patch_to_lead() {
    let mut select = PatchAuditionSelect::default();
    select.open(PatchAuditionContext {
        catalog: PatchCatalogSnapshot::Ready(vec![
            entry(MONO).with_known_mono(None),
            entry(POLY),
            entry("Warm Pad.fxp"),
        ]),
        initial_role: Some(PatchRole::Chord),
        ..Default::default()
    });
    select.request_select();
    add_theremin_to_chord(&mut select);

    let opened = select.select().unwrap();
    assert_eq!(listed(opened, PatchRole::Lead), [MONO]);
    assert!(!listed(opened, PatchRole::Chord).contains(&MONO.to_string()));
    assert!(listed(opened, PatchRole::Chord).contains(&POLY.to_string()));

    // 同じオーバーレイの中で開き直しても、足した正規表現の分類のまま。
    press(&mut select, KeyCode::Enter);
    select.request_select();
    let reopened = select.select().unwrap();
    assert_eq!(listed(reopened, PatchRole::Lead), [MONO]);
    assert!(listed(reopened, PatchRole::Chord).contains(&POLY.to_string()));
}

#[test]
fn marking_again_without_the_pattern_returns_the_original_category() {
    let chord = [("chord".to_string(), "theremin".to_string())];
    let mut entries = [entry(MONO).with_known_mono(Some("Misc".to_string()))];

    mark_monophonic(&mut entries, &chord);
    assert_eq!(entries[0].selector_category(), Some(MONOPHONIC));

    mark_monophonic(&mut entries, &[]);
    assert_eq!(entries[0].selector_category(), Some("Misc"));
}
