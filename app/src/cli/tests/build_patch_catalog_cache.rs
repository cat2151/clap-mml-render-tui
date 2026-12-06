use super::*;

#[test]
fn build_patch_catalog_cache_subcommand_is_recognized() {
    assert_eq!(
        parse_cli_from(["cmrt", "build-patch-catalog-cache"]).unwrap(),
        CliAction::BuildPatchCatalogCache {
            remeasure: Vec::new()
        }
    );
}

#[test]
fn build_patch_catalog_cache_takes_kinds_to_remeasure() {
    use clap_mml_render_tui::patch_catalog_cache::MeasurementKind;
    assert_eq!(
        parse_cli_from([
            "cmrt",
            "build-patch-catalog-cache",
            "--remeasure",
            "load,drum-kit",
            "--remeasure",
            "cc1",
        ])
        .unwrap(),
        CliAction::BuildPatchCatalogCache {
            remeasure: vec![
                MeasurementKind::Load,
                MeasurementKind::DrumKit,
                MeasurementKind::Cc1
            ]
        }
    );
    assert_eq!(
        parse_cli_from(["cmrt", "build-patch-catalog-cache", "--remeasure", "sfz"]).unwrap(),
        CliAction::BuildPatchCatalogCache {
            remeasure: vec![MeasurementKind::Sfz]
        }
    );
    assert!(parse_cli_from(["cmrt", "build-patch-catalog-cache", "--remeasure", "all"]).is_err());
}

#[test]
fn export_portable_subcommand_is_recognized() {
    assert_eq!(
        parse_cli_from(["cmrt", "export-portable"]).unwrap(),
        CliAction::ExportPortable
    );
}
