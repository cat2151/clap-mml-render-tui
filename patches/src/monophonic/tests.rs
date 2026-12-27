use super::*;
use crate::PatchRoleIndex;

const OB_XF: &str = "OB-Xf";
const SURGE: &str = "Surge XT";

fn candidate<'a>(
    plugin: &'a str,
    display: &'a str,
    category: Option<&'a str>,
    mono: bool,
) -> MonophonicCandidate<'a> {
    MonophonicCandidate {
        mono,
        role: PatchRoleInput {
            display,
            normalized_display: display,
            selector_category: category,
            plugin: Some(plugin),
        },
    }
}

/// 選ばれた音色に印を付けてから、plugin ごとに索引を組む。
fn marked_index(
    candidates: &[MonophonicCandidate<'_>],
    user_presets: &[(String, String)],
    plugin: &str,
) -> PatchRoleIndex {
    let moved = monophonic_chord_indices(candidates, user_presets);
    PatchRoleIndex::build(
        candidates
            .iter()
            .enumerate()
            .filter(|(_, candidate)| candidate.role.plugin == Some(plugin))
            .map(|(index, candidate)| PatchRoleInput {
                selector_category: if moved.contains(&index) {
                    Some(MONOPHONIC)
                } else {
                    candidate.role.selector_category
                },
                ..candidate.role
            }),
        user_presets,
    )
}

#[test]
fn a_mono_chord_patch_moves_to_lead_and_a_poly_one_stays() {
    let candidates = [
        candidate(OB_XF, "bright mono brass", None, true),
        candidate(OB_XF, "brassy", None, false),
        // category だけが chord の根拠になる音色。
        candidate(OB_XF, "pursuit mono", Some("Brass"), true),
    ];
    assert_eq!(monophonic_chord_indices(&candidates, &[]), [0, 2]);

    let index = marked_index(&candidates, &[], OB_XF);
    for moved in ["bright mono brass", "pursuit mono"] {
        assert_eq!(index.role_of(moved), Some(PatchRole::Lead), "{moved}");
        assert_eq!(index.preset_label_of(moved), Some(MONOPHONIC), "{moved}");
    }
    assert_eq!(index.candidates(PatchRole::Chord), ["brassy"]);
    assert_eq!(index.preset_label_of("brassy"), Some("brass"));
}

#[test]
fn mono_patches_of_the_other_roles_stay() {
    let expected = [
        ("sub bass", PatchRole::Bass),
        ("solo lead", PatchRole::Lead),
        ("snare", PatchRole::Drum),
        ("brass sequence", PatchRole::Triggered),
        ("plain", PatchRole::Etc),
    ];
    let candidates = expected.map(|(display, _)| candidate(OB_XF, display, None, true));
    assert!(monophonic_chord_indices(&candidates, &[]).is_empty());

    let index = marked_index(&candidates, &[], OB_XF);
    for (display, role) in expected {
        assert_eq!(index.role_of(display), Some(role), "{display}");
        assert_ne!(
            index.preset_label_of(display),
            Some(MONOPHONIC),
            "{display}"
        );
    }
}

#[test]
fn a_patch_without_a_mono_verdict_stays_in_chord() {
    let candidates = [candidate(SURGE, "solo violin", None, false)];
    assert!(monophonic_chord_indices(&candidates, &[]).is_empty());
    assert_eq!(
        marked_index(&candidates, &[], SURGE).role_of("solo violin"),
        Some(PatchRole::Chord)
    );
}

#[test]
fn only_the_mono_side_of_a_shared_display_moves() {
    // 同じ display が、mono の側では chord、もう一方の側では bass になる組も混ぜる。
    let candidates = [
        candidate(SURGE, "solo violin", None, false),
        candidate(OB_XF, "solo violin", None, true),
        candidate(OB_XF, "growl", Some("Brass"), true),
        candidate(SURGE, "growl", Some("Basses"), true),
    ];
    assert_eq!(monophonic_chord_indices(&candidates, &[]), [1, 2]);

    let ob_xf = marked_index(&candidates, &[], OB_XF);
    let surge = marked_index(&candidates, &[], SURGE);
    assert_eq!(ob_xf.role_of("solo violin"), Some(PatchRole::Lead));
    assert_eq!(surge.role_of("solo violin"), Some(PatchRole::Chord));
    assert_eq!(ob_xf.role_of("growl"), Some(PatchRole::Lead));
    assert_eq!(surge.role_of("growl"), Some(PatchRole::Bass));
}

#[test]
fn user_chord_patterns_lose_to_the_mono_verdict_and_user_bass_patterns_win() {
    // `mono` は印そのものの綴りにも当たる。
    let user = [("chord", "theremin"), ("chord", "mono"), ("bass", "growl")]
        .map(|(role, pattern)| (role.to_string(), pattern.to_string()));
    let candidates = [
        candidate(OB_XF, "theremin", None, true),
        candidate(OB_XF, "brass growl", None, true),
    ];
    assert_eq!(monophonic_chord_indices(&candidates, &user), [0]);

    let index = marked_index(&candidates, &user, OB_XF);
    assert_eq!(index.role_of("theremin"), Some(PatchRole::Lead));
    assert_eq!(index.preset_label_of("theremin"), Some(MONOPHONIC));
    assert_eq!(index.role_of("brass growl"), Some(PatchRole::Bass));
}
