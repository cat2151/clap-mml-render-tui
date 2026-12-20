use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use super::*;
use crate::realtime_play::PatchVoicing;
use crate::tui::voicing::CatalogVoicings;

/// 実 catalog cache から画面と同じ経路で作った和音の行の候補に、mono の音色が 1 つも出ないこと。
#[test]
#[ignore = "real catalog cache is required: set CMRT_TEST_CATALOG_CACHE"]
fn no_mono_patch_of_the_installed_catalog_is_offered_to_the_chord_row() {
    let Ok(cache) = std::env::var("CMRT_TEST_CATALOG_CACHE") else {
        eprintln!("skip: CMRT_TEST_CATALOG_CACHE is not set");
        return;
    };
    let (mut snapshot, voicings) =
        crate::patch_catalog_cache::load_from(std::path::Path::new(&cache))
            .unwrap()
            .into_parts();
    snapshot.rebuild_patch_roles(&crate::history::load_mml_patch_filter_presets());
    let voicings: HashMap<String, PatchVoicing> = voicings.into_iter().collect();
    let catalog = CatalogVoicings::default();
    catalog.load_persisted(voicings.clone());

    let patch_roles = snapshot.patch_roles().clone();
    let plugins = PatchPlugins::from_catalog(snapshot.patch_plugins().plugins().to_vec());
    let patch_load = PatchLoadState::Ready(Arc::new(snapshot));
    let voicing = VoicingState::with_catalog_voicings(
        Default::default(),
        Default::default(),
        crate::voicing_sources::VoicingSourceRefresh::disabled(),
        VoicingPolicies::with_patch_load_state(
            &Config::default(),
            Arc::new(Mutex::new(patch_load.clone())),
        ),
        catalog,
    );
    let chord_catalog = cmrt_chord::ChordProgressionCatalog::default();
    let ctx = GridSequencerContext {
        patch_dirs_configured: true,
        patch_load: &patch_load,
        load_measurements: None,
        chord_catalog: &chord_catalog,
        voicing: &voicing,
        patch_roles: Cow::Borrowed(&patch_roles),
        chord_source_updated: false,
        catalog_notes: &[],
    };
    let candidates = candidates_for_purpose(&ctx, GridPatchPurpose::Chord, &[PatchRole::Chord]);
    let mono = |patch: &str| voicings.get(patch) == Some(&PatchVoicing::Mono);

    let offered: HashSet<&str> = candidates.iter().copied().collect();
    let tyrell: Vec<&String> = voicings
        .keys()
        .filter(|patch| patch.starts_with("05 Chords/") && mono(patch))
        .collect();
    assert_eq!(tyrell.len(), 11, "{tyrell:?}");
    assert!(tyrell.iter().all(|patch| !offered.contains(patch.as_str())));
    assert!(candidates.iter().all(|patch| !mono(patch)));

    let kept_out: Vec<&str> = patch_roles
        .candidates(PatchRole::Chord)
        .iter()
        .map(String::as_str)
        .filter(|patch| mono(patch))
        .collect();
    eprintln!("offered: {}", per_plugin_counts(&candidates, &plugins));
    eprintln!("kept out: {}", per_plugin_counts(&kept_out, &plugins));
    for patch in &tyrell {
        eprintln!("{patch}: {:?}", patch_roles.role_of(patch));
    }
    assert!(!kept_out.is_empty() && kept_out.iter().all(|patch| !offered.contains(patch)));
}
