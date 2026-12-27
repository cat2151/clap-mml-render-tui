use std::collections::BTreeMap;

use cmrt_patches::PatchRole;

use super::*;
use crate::patch_plugins::CatalogPlugin;

const THEREMIN: &str = "Misc/Theremin.fxp";
const VIOLIN: &str = "Strings/Solo Violin.fxp";
const PAD: &str = "Pads/Warm Pad.fxp";

fn snapshot(displays: &[&str]) -> PatchCatalogSnapshot {
    let plugin_path = "/clap/Surge XT.clap";
    let plugin_id = Some(cmrt_runtime::SURGE_XT_PLUGIN_ID.to_string());
    let info = cmrt_core::AudioPluginInfo::new("Surge XT", plugin_path, plugin_id.clone(), None);
    let audio: Vec<_> = displays
        .iter()
        .map(|display| info.describe_patch(display, None))
        .collect();
    let pairs = audio
        .iter()
        .map(|patch| {
            (
                patch.reference.display.clone(),
                patch.normalized_display.clone(),
            )
        })
        .collect();
    let plugin = CatalogPlugin {
        name: "Surge XT".to_string(),
        plugin_path: plugin_path.to_string(),
        plugin_id,
        base: cmrt_runtime::PatchBase::None,
        dirs: Vec::new(),
        resolved_patches: None,
        source_notices: Vec::new(),
    };
    PatchCatalogSnapshot::new(pairs, audio, vec![plugin], Vec::new(), BTreeMap::new())
}

fn presets(role: &str, pattern: &str) -> Vec<(String, String)> {
    vec![(role.to_string(), pattern.to_string())]
}

fn category(snapshot: &PatchCatalogSnapshot, index: usize) -> Option<&str> {
    snapshot.audio_patches()[index].selector_category.as_deref()
}

#[test]
fn only_the_known_mono_chord_patch_moves() {
    let mut snapshot = snapshot(&[VIOLIN, PAD]);
    snapshot.set_known_mono([0]);
    snapshot.rebuild_patch_roles(&[]);

    let roles = snapshot.patch_roles();
    assert_eq!(roles.role_of(VIOLIN), Some(PatchRole::Lead));
    assert_eq!(roles.preset_label_of(VIOLIN), Some(MONOPHONIC));
    assert_eq!(roles.role_of(PAD), Some(PatchRole::Chord));
}

#[test]
fn a_chord_pattern_added_while_running_moves_the_mono_patch_and_removing_it_moves_it_back() {
    let mut snapshot = snapshot(&[THEREMIN, PAD]);
    snapshot.set_known_mono([0]);
    snapshot.rebuild_patch_roles(&[]);
    let original_role = snapshot.patch_roles().role_of(THEREMIN);
    let original_category = category(&snapshot, 0).map(str::to_string);
    assert_eq!(original_role, Some(PatchRole::Etc));

    snapshot.rebuild_patch_roles(&presets("chord", "theremin"));
    assert_eq!(
        snapshot.patch_roles().role_of(THEREMIN),
        Some(PatchRole::Lead)
    );
    assert_eq!(category(&snapshot, 0), Some(MONOPHONIC));

    snapshot.rebuild_patch_roles(&[]);
    assert_eq!(snapshot.patch_roles().role_of(THEREMIN), original_role);
    assert_eq!(category(&snapshot, 0), original_category.as_deref());
}

#[test]
fn a_bass_pattern_added_after_the_mark_takes_the_patch() {
    let mut snapshot = snapshot(&[VIOLIN]);
    snapshot.set_known_mono([0]);
    snapshot.rebuild_patch_roles(&[]);

    snapshot.rebuild_patch_roles(&presets("bass", "violin"));
    assert_eq!(
        snapshot.patch_roles().role_of(VIOLIN),
        Some(PatchRole::Bass)
    );
}

#[test]
fn a_category_set_by_the_host_survives_rebuilding() {
    let mut snapshot = snapshot(&[THEREMIN]);
    snapshot.set_known_mono([0]);
    snapshot.set_selector_category(0, "Basses");
    snapshot.rebuild_patch_roles(&[]);

    assert_eq!(category(&snapshot, 0), Some("Basses"));
}

#[test]
fn replacing_the_known_mono_patches_returns_the_old_ones() {
    let mut snapshot = snapshot(&[VIOLIN, PAD]);
    snapshot.set_known_mono([0]);
    snapshot.rebuild_patch_roles(&[]);
    snapshot.set_known_mono([1]);
    snapshot.rebuild_patch_roles(&[]);

    let roles = snapshot.patch_roles();
    assert_eq!(roles.role_of(VIOLIN), Some(PatchRole::Chord));
    assert_eq!(roles.role_of(PAD), Some(PatchRole::Lead));
}
