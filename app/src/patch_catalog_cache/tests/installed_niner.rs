use std::sync::Arc;

use cmrt_patch_select::{host_patch_catalog, PatchAuditionContext, PatchAuditionSelect};
use cmrt_patches::{DrumPatchRole, PatchRole};
use cmrt_tui_core::patch_load::PatchLoadState;

use super::*;

/// Niner 1.0.1 の factory 音色と、play server が `selector_category` に載せる部位。
const NINER_FACTORY_PARTS: [(&str, DrumPatchRole); 14] = [
    ("Clean Sub", DrumPatchRole::Kick),
    ("Punchy Techno", DrumPatchRole::Kick),
    ("909-ish", DrumPatchRole::Kick),
    ("808", DrumPatchRole::Kick),
    ("909", DrumPatchRole::Kick),
    ("Init", DrumPatchRole::Kick),
    ("overdose", DrumPatchRole::Kick),
    ("psy", DrumPatchRole::Kick),
    ("tight", DrumPatchRole::Kick),
    ("niner", DrumPatchRole::Kick),
    ("sd1", DrumPatchRole::Snare),
    ("sd2", DrumPatchRole::Snare),
    ("hh", DrumPatchRole::HiHat),
    ("clap", DrumPatchRole::Percussion),
];

/// 実生成した catalog cache を TUI 起動時と同じ手順（音高追従表の適用 → ユーザーの Role preset で
/// 索引を作る）で読み、Niner の全音色が grid の部位行に入り、selector で選べて、
/// 選んだ音色が Niner の参照として送られることを確かめる。
///
/// `CMRT_TEST_CATALOG_CACHE` に `build-patch-catalog-cache` が書いた catalog.json の path を渡す。
#[test]
#[ignore = "real catalog cache is required: set CMRT_TEST_CATALOG_CACHE"]
fn installed_catalog_puts_every_niner_preset_on_its_drum_row() {
    let Ok(cache) = std::env::var("CMRT_TEST_CATALOG_CACHE") else {
        eprintln!("skip: CMRT_TEST_CATALOG_CACHE is not set");
        return;
    };
    let cache = PathBuf::from(cache);
    let app_dir = cache
        .ancestors()
        .nth(3)
        .expect("catalog.json は <app dir>/patch-catalog/cache/ の下にある");
    let (mut snapshot, _) = load_from(&cache).unwrap().into_parts();
    let table = crate::pitch_tracking_table::load_in(app_dir).unwrap();
    cmrt_patch_select::pitch_tracking::apply_to_snapshot(&mut snapshot, &table);
    snapshot.rebuild_patch_roles(&crate::history::load_mml_patch_filter_presets());

    let niner_rows: Vec<&str> = snapshot
        .pairs()
        .iter()
        .map(|(display, _)| display.as_str())
        .filter(|display| display.starts_with("niner.clap/"))
        .collect();
    let mut expected: Vec<String> = NINER_FACTORY_PARTS
        .iter()
        .map(|(name, _)| format!("niner.clap/{name}.niner"))
        .collect();
    let mut listed: Vec<String> = niner_rows.iter().map(|s| s.to_string()).collect();
    expected.sort();
    listed.sort();
    assert_eq!(
        listed, expected,
        "catalog の Niner 行が factory 14 件と違う"
    );

    let state = PatchLoadState::Ready(Arc::new(snapshot));
    let host = host_patch_catalog(&state);
    let index = &host.patch_role_index;
    for (name, part) in NINER_FACTORY_PARTS {
        let display = format!("niner.clap/{name}.niner");
        assert_eq!(index.role_of(&display), Some(PatchRole::Drum), "{display}");
        assert_eq!(index.drum_role_of(&display), Some(part), "{display}");
        let label = match part {
            DrumPatchRole::Kick => "kick",
            DrumPatchRole::Snare => "snare",
            DrumPatchRole::HiHat => "hi-hat",
            DrumPatchRole::Percussion => "percussion",
        };
        assert_eq!(index.preset_label_of(&display), Some(label), "{display}");
        assert!(
            index.drum_candidates(part).contains(&display),
            "{display} が {part:?} 行の候補に無い"
        );

        let mut select = PatchAuditionSelect::default();
        select.open(PatchAuditionContext {
            catalog: host.catalog.clone(),
            patch_role_index: host.patch_role_index.clone(),
            initial_role: Some(PatchRole::Drum),
            load_measurements: host.load_measurements.clone(),
            filter_presets: crate::history::load_mml_patch_filter_presets(),
            ..Default::default()
        });
        select.set_patch(Some(display.clone()));
        select.request_select();
        let selected = select
            .select()
            .expect("catalog cache should open the selector")
            .selected()
            .map(str::to_string);
        assert_eq!(selected.as_deref(), Some(display.as_str()));

        let wire = cmrt_core::wire_from_display(&display);
        assert_eq!(wire, format!("{display}:"));
        let parsed = cmrt_core::parse_patch_wire(&wire).unwrap();
        eprintln!("{display}: part={part:?} wire={wire:?} parsed={parsed:?}");

        // 保存された MML 先頭 JSON から読み戻した表示名が、同じ catalog 行と部位へ戻る。
        let saved = serde_json::json!({ cmrt_core::PATCH_JSON_KEY: wire }).to_string();
        let restored =
            cmrt_core::patch_display_from_embedded_json(&serde_json::from_str(&saved).unwrap());
        let restored = restored.unwrap_or_else(|| panic!("読み戻せない: {saved}"));
        assert_eq!(restored, display, "{saved}");
        assert_eq!(index.drum_role_of(&restored), Some(part), "{saved}");
    }
    for part in DrumPatchRole::ALL {
        let count = index
            .drum_candidates(part)
            .iter()
            .filter(|display| display.starts_with("niner.clap/"))
            .count();
        eprintln!("niner rows on {part:?}: {count}");
    }
}
