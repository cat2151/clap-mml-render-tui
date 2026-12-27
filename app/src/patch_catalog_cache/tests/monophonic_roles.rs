use std::collections::BTreeSet;

use cmrt_patches::{monophonic::MONOPHONIC, PatchRole, PatchRoleIndex, PatchRoleInput};
use cmrt_realtime_play::PatchVoicing;
use cmrt_tui_core::patch_catalog_cache::load_unclassified;
use cmrt_tui_core::patch_load::PatchCatalogSnapshot;
use cmrt_tui_core::voicing_layers::VoicingLayers;

use super::*;

const SURGE_VIOLIN: &str = "patches_factory/Strings/Solo Violin.fxp";
const VAST_BRASS: &str = "BR Solo Brass.vvp";

fn layers(entries: &[(&str, PatchVoicing)]) -> VoicingLayers {
    let mut layers = VoicingLayers::default();
    for (patch, voicing) in entries {
        layers.shared.insert(patch, *voicing);
    }
    layers
}

fn role_of(snapshot: &PatchCatalogSnapshot, display: &str) -> Option<PatchRole> {
    snapshot.patch_roles().role_of(display)
}

#[test]
fn loading_moves_mono_chord_patches_and_leaves_surge_alone_without_its_table() {
    let path = temp_path("monophonic_roles");
    let vast = catalog_metadata_plugin();
    let cache = CacheFile {
        format_version: CACHE_FORMAT_VERSION,
        patches: vec![
            cached_patch(SURGE_VIOLIN, 1),
            cached_patch_for(&vast, VAST_BRASS, 1),
        ],
        plugins: vec![plugin(), vast],
        patch_voicings: BTreeMap::from([(VAST_BRASS.to_string(), PatchVoicing::Mono)]),
        catalog_notes: Vec::new(),
    };
    write_cache(&path, &cache).unwrap();

    let (without_table, _) = load_from(&path).unwrap().into_parts();
    let table = layers(&[(SURGE_VIOLIN, PatchVoicing::Mono)]);
    let (mut with_table, _) = load_unclassified(&path, &table).unwrap().into_parts();
    with_table.rebuild_patch_roles(&[]);
    let _ = fs::remove_file(path);

    assert_eq!(role_of(&without_table, VAST_BRASS), Some(PatchRole::Lead));
    assert_eq!(
        role_of(&without_table, SURGE_VIOLIN),
        Some(PatchRole::Chord)
    );
    assert_eq!(role_of(&with_table, VAST_BRASS), Some(PatchRole::Lead));
    assert_eq!(role_of(&with_table, SURGE_VIOLIN), Some(PatchRole::Lead));
}

/// 単音の印を付ける前の category で組んだ索引。
fn unmarked_roles(
    snapshot: &PatchCatalogSnapshot,
    user_presets: &[(String, String)],
) -> PatchRoleIndex {
    PatchRoleIndex::build(
        snapshot
            .audio_patches()
            .iter()
            .enumerate()
            .map(|(index, patch)| PatchRoleInput {
                display: &patch.reference.display,
                normalized_display: &patch.normalized_display,
                selector_category: match snapshot.known_mono().get(&index) {
                    Some(unmarked) => unmarked.as_deref(),
                    None => patch.selector_category.as_deref(),
                },
                plugin: snapshot
                    .patch_plugins()
                    .audio_info_for_ref(&patch.reference)
                    .ok()
                    .map(|info| info.name.as_str()),
            }),
        user_presets,
    )
}

/// 単音と分かっている音色のうち、`roles` で `role` に入る物。
fn mono_in(
    snapshot: &PatchCatalogSnapshot,
    roles: &PatchRoleIndex,
    role: PatchRole,
) -> BTreeSet<String> {
    snapshot
        .known_mono()
        .keys()
        .map(|&index| &snapshot.audio_patches()[index].reference.display)
        .filter(|display| roles.role_of(display) == Some(role))
        .cloned()
        .collect()
}

fn assert_only_mono_chord_patches_moved(
    snapshot: &PatchCatalogSnapshot,
    user_presets: &[(String, String)],
) -> BTreeSet<String> {
    let before = unmarked_roles(snapshot, user_presets);
    let after = snapshot.patch_roles();
    let expected = mono_in(snapshot, &before, PatchRole::Chord);
    let moved: BTreeSet<String> = snapshot
        .pairs()
        .iter()
        .map(|(display, _)| display)
        .filter(|display| before.role_of(display) != after.role_of(display))
        .cloned()
        .collect();
    assert_eq!(moved, expected);
    assert!(mono_in(snapshot, after, PatchRole::Chord).is_empty());
    for display in &moved {
        assert_eq!(after.role_of(display), Some(PatchRole::Lead), "{display}");
        assert_eq!(after.preset_label_of(display), Some(MONOPHONIC));
    }
    for role in PatchRole::ALL {
        let (old, new) = (before.candidates(role).len(), after.candidates(role).len());
        eprintln!("{}: {old} -> {new}", role.key());
        let expected = match role {
            PatchRole::Chord => old - moved.len(),
            PatchRole::Lead => old + moved.len(),
            _ => old,
        };
        assert_eq!(new, expected, "{}", role.key());
    }
    moved
}

/// 実 catalog cache と、同じ設定ディレクトリにある Surge XT の判定表を読む。
#[test]
#[ignore = "real catalog cache is required: set CMRT_TEST_CATALOG_CACHE"]
fn installed_mono_chord_patches_move_to_lead_and_nothing_else_moves() {
    let Ok(cache) = std::env::var("CMRT_TEST_CATALOG_CACHE") else {
        eprintln!("skip: CMRT_TEST_CATALOG_CACHE is not set");
        return;
    };
    let cache = Path::new(&cache);
    let (layers, errors) = VoicingLayers::load_persisted(cache.ancestors().nth(3).unwrap());
    assert!(errors.is_empty(), "{errors:?}");
    assert_ne!(layers, VoicingLayers::default(), "Surge XT の判定表が無い");

    let started = Instant::now();
    let (mut snapshot, _) = load_unclassified(cache, &layers).unwrap().into_parts();
    snapshot.rebuild_patch_roles(&[]);
    eprintln!("load: {} ms", started.elapsed().as_millis());

    let moved = assert_only_mono_chord_patches_moved(&snapshot, &[]);
    let mut by_plugin: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for display in &moved {
        let plugin = snapshot.patch_plugins().for_patch(display).unwrap();
        by_plugin
            .entry(plugin.name.clone())
            .or_default()
            .push(display);
    }
    for (plugin, displays) in &by_plugin {
        eprintln!("{plugin}: {}", displays.len());
        for display in displays {
            eprintln!("  {display}");
        }
    }
    assert!(!moved.is_empty());

    // 起動中に Chord へ正規表現を足し、消す。
    let chord = [("chord".to_string(), "lead".to_string())];
    let started = Instant::now();
    snapshot.rebuild_patch_roles(&chord);
    let rebuild_ms = started.elapsed().as_millis();
    let started = Instant::now();
    unmarked_roles(&snapshot, &chord);
    eprintln!(
        "rebuild: {rebuild_ms} ms (index only: {} ms)",
        started.elapsed().as_millis()
    );
    let with_pattern = assert_only_mono_chord_patches_moved(&snapshot, &chord);
    eprintln!("moved with a chord pattern: {}", with_pattern.len());
    assert!(with_pattern.len() > moved.len());

    snapshot.rebuild_patch_roles(&[]);
    assert_eq!(assert_only_mono_chord_patches_moved(&snapshot, &[]), moved);

    // 判定表が無ければ、Surge XT の分だけが元の分類のまま残る。
    let (without_table, _) = load_from(cache).unwrap().into_parts();
    let moved_without_table = assert_only_mono_chord_patches_moved(&without_table, &[]);
    let others: BTreeSet<String> = moved
        .iter()
        .filter(|display| snapshot.patch_plugins().for_patch(display).unwrap().name != "Surge XT")
        .cloned()
        .collect();
    assert_eq!(moved_without_table, others);
}
