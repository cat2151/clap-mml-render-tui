use super::super::tests::{catalog, floe, sforzando, surge, TempDir};
use super::super::write;
use super::*;
use cmrt_core::AudioEffectCatalog;
use cmrt_tui_core::patch_catalog_cache::cc1::{
    Cache as Cc1Cache, Record, RoutingClassification, FORMAT_VERSION as CC1_FORMAT_VERSION,
};
use cmrt_tui_core::patch_catalog_cache::portable::SFZ_DIR;

const SURGE: &str = "patches_factory/Leads/Factory Lead.fxp";
const KIT: &str = "Free Sounds/Drums/kit.sfz";
const HARP: &str = "Celtic Harp/Celtic Harp Factory Presets/Harp.floe-preset";

fn routing(version: &str) -> Observation {
    Observation::Routing {
        plugin_version: version.to_string(),
        classification: RoutingClassification::Vibrato,
        evidence: "C:/patches/evidence".to_string(),
    }
}

#[test]
fn rows_written_to_portable_read_back_as_measurement_keys_and_values() {
    let temp = TempDir::new("reader");
    let mut catalog = catalog(&[(surge(), SURGE), (sforzando(), KIT), (floe(), HARP)]);
    let kit = &mut catalog.patches[1].measurement;
    kit.sfz_sample_files = Some(3);
    kit.sfz_sample_bytes = Some(1234);
    kit.drum_kit = true;
    kit.drum_kit_notes = Some(vec![36]);
    let records = vec![
        Record::new(catalog.patches[0].audio.reference.clone(), routing("1.3.4")),
        Record::new(
            catalog.patches[1].audio.reference.clone(),
            Observation::MeasurementFailed {
                routing_unresolved: "r".to_string(),
                plugin_version: None,
                error: "CLAP を開けません".to_string(),
            },
        ),
    ];
    let cc1 = Cc1Cache {
        format_version: CC1_FORMAT_VERSION,
        records,
    };
    write(
        &temp.portable(),
        &catalog,
        &cc1,
        &AudioEffectCatalog::default(),
        None,
    )
    .unwrap();
    // 壊れた file は飛ばして残りを読む。
    fs::write(temp.portable().join(SFZ_DIR).join("broken.json"), "{").unwrap();

    let portable = read(&temp.portable());

    let surge = Key::new(cmrt_runtime::SURGE_XT_PLUGIN_ID, SURGE);
    let kit = Key::new(cmrt_runtime::SFORZANDO_PLUGIN_ID, KIT);
    let harp = Key::new(cmrt_runtime::FLOE_PLUGIN_ID, HARP);
    assert_eq!(portable.load.len(), 3);
    assert_eq!(portable.load[&surge].second_load_ms, Some(0));
    assert_eq!(portable.load[&kit].second_load_ms, Some(1));
    assert_eq!(
        portable.sfz.keys().collect::<Vec<_>>(),
        vec![&kit],
        "sfz 集計は .sfz の行だけ"
    );
    assert_eq!(
        portable.sfz[&kit],
        Some(SfzWeight {
            files: 3,
            bytes: 1234
        })
    );
    assert_eq!(
        portable.drum_kit.len(),
        2,
        "drum kit は .sfz と Floe preset の行だけ"
    );
    assert_eq!(portable.drum_kit[&kit].drum_kit_notes, Some(vec![36]));
    assert!(!portable.drum_kit[&harp].drum_kit);
    // version の無い CC1 判定と、CC1 判定の無い行は取り込まない。
    let cc1_keys: Vec<&Key> = portable.cc1.keys().collect();
    assert_eq!(
        cc1_keys,
        vec![&Key::with_plugin_version(
            cmrt_runtime::SURGE_XT_PLUGIN_ID,
            SURGE,
            "1.3.4"
        )]
    );
}

#[test]
fn a_missing_dir_reads_as_empty() {
    let temp = TempDir::new("reader_missing");
    let portable = read(&temp.portable());
    assert!(portable.load.is_empty() && portable.cc1.is_empty());
}
