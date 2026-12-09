use super::*;

mod build_patch_catalog_cache;
mod play_server;

#[test]
fn version_reports_rubber_band_api_and_revision() {
    let CliAction::Version(version) = parse_cli_from(["cmrt", "--version"]).unwrap() else {
        panic!("--version should return version text");
    };
    assert!(version.contains("Rubber Band C API 3"));
    assert!(version.contains(rubberband_ffi::GIT_REVISION));
}

#[test]
fn update_subcommand_is_recognized() {
    assert_eq!(
        parse_cli_from(["cmrt", "update"]).unwrap(),
        CliAction::Update
    );
}

#[test]
fn update_subcommand_takes_precedence_over_cli_mml_mode() {
    assert_ne!(
        parse_cli_from(["cmrt", "update"]).unwrap(),
        CliAction::CliMml("update".to_string())
    );
}

#[test]
fn check_subcommand_is_recognized() {
    assert_eq!(parse_cli_from(["cmrt", "check"]).unwrap(), CliAction::Check);
}

#[test]
fn scan_loops_subcommand_is_recognized() {
    assert_eq!(
        parse_cli_from(["cmrt", "scan-loops"]).unwrap(),
        CliAction::ScanLoops
    );
}

#[test]
fn build_voicing_cache_subcommand_is_recognized() {
    assert_eq!(
        parse_cli_from(["cmrt", "build-voicing-cache"]).unwrap(),
        CliAction::BuildVoicingCache { force: false }
    );
    assert_eq!(
        parse_cli_from(["cmrt", "build-voicing-cache", "--force"]).unwrap(),
        CliAction::BuildVoicingCache { force: true }
    );
}

#[test]
fn build_pitch_tracking_subcommand_takes_the_output_path() {
    assert_eq!(
        parse_cli_from(["cmrt", "build-pitch-tracking", "--output", "out.json"]).unwrap(),
        CliAction::BuildPitchTracking(
            clap_mml_render_tui::pitch_tracking_builder::BuildPitchTrackingRequest {
                output: PathBuf::from("out.json"),
            }
        )
    );
    assert!(parse_cli_from(["cmrt", "build-pitch-tracking"]).is_err());
}

#[test]
fn generate_tr909_sfz_takes_no_subcommand_arguments() {
    assert_eq!(
        parse_cli_from(["cmrt", "generate-tr909-sfz"]).unwrap(),
        CliAction::GenerateTr909Sfz
    );
    for arguments in [
        &["--input", "samples"][..],
        &["--output", "kit.sfz"],
        &["--flac"],
        &["--force"],
        &["samples"],
    ] {
        let args = ["cmrt", "generate-tr909-sfz"]
            .into_iter()
            .chain(arguments.iter().copied());
        assert!(parse_cli_from(args).is_err());
    }
}

/// 診断の `--config` は省略でき、渡せばそのパスがそのまま届く。
/// 実ユーザーの config.toml を書き換えて戻す運用（戻し忘れが即事故）を無くすための入口。
#[test]
fn patch_roles_subcommand_takes_an_optional_config_path() {
    assert_eq!(
        parse_cli_from(["cmrt", "patch-roles"]).unwrap(),
        CliAction::PatchRoles { config: None }
    );
    assert_eq!(
        parse_cli_from(["cmrt", "patch-roles", "--config", "/tmp/try.toml"]).unwrap(),
        CliAction::PatchRoles {
            config: Some(PathBuf::from("/tmp/try.toml"))
        }
    );
}

/// `render-mml` は音色も MML も省略でき、複数の `--patch` を並べられる。
#[test]
fn render_mml_subcommand_collects_every_patch_option() {
    assert_eq!(
        parse_cli_from(["cmrt", "render-mml"]).unwrap(),
        CliAction::RenderMml(RenderMmlRequest::default())
    );
    assert_eq!(
        parse_cli_from([
            "cmrt",
            "render-mml",
            "--config",
            "/tmp/try.toml",
            "--patch",
            "AR Accent Arp.vvp",
            "--patch",
            "Pads/Pad 1.fxp",
            "--out-dir",
            "/tmp/wav",
            "--poly-check",
            "cde",
        ])
        .unwrap(),
        CliAction::RenderMml(RenderMmlRequest {
            config: Some(PathBuf::from("/tmp/try.toml")),
            patches: vec![
                "AR Accent Arp.vvp".to_string(),
                "Pads/Pad 1.fxp".to_string()
            ],
            plugin: None,
            mml: Some("cde".to_string()),
            out_dir: Some(PathBuf::from("/tmp/wav")),
            poly_check: true,
            verify: false,
        })
    );
}

#[test]
fn render_mml_can_verify_every_patch_for_one_plugin() {
    assert_eq!(
        parse_cli_from(["cmrt", "render-mml", "--plugin", "Floe", "--verify", "o3c",]).unwrap(),
        CliAction::RenderMml(RenderMmlRequest {
            plugin: Some("Floe".to_string()),
            verify: true,
            mml: Some("o3c".to_string()),
            ..RenderMmlRequest::default()
        })
    );
}

#[test]
fn inspect_daw_cache_accepts_optional_out_dir() {
    assert_eq!(
        parse_cli_from(["cmrt", "inspect-daw-cache"]).unwrap(),
        CliAction::InspectDawCache(InspectDawCacheRequest::default())
    );
    assert_eq!(
        parse_cli_from(["cmrt", "inspect-daw-cache", "--out-dir", "out"]).unwrap(),
        CliAction::InspectDawCache(InspectDawCacheRequest {
            out_dir: Some(PathBuf::from("out")),
            delete_broken: false,
        })
    );
    assert_eq!(
        parse_cli_from(["cmrt", "inspect-daw-cache", "--delete-broken"]).unwrap(),
        CliAction::InspectDawCache(InspectDawCacheRequest {
            out_dir: None,
            delete_broken: true,
        })
    );
}

#[test]
fn live_chord_check_accepts_the_realtime_reproduction_options() {
    assert_eq!(
        parse_cli_from([
            "cmrt",
            "live-chord-check",
            "--config",
            "/tmp/try.toml",
            "--patch",
            "PD Dirty Layer Pad.vvp",
            "--key",
            "Key=G",
            "--step-ms",
            "750",
            "--out",
            "/tmp/chords.wav",
            "--verify",
            "I-IV-V-I",
        ])
        .unwrap(),
        CliAction::LiveChordCheck(LiveChordCheckRequest {
            config: Some(PathBuf::from("/tmp/try.toml")),
            patch: "PD Dirty Layer Pad.vvp".to_string(),
            key: "Key=G".to_string(),
            degrees: "I-IV-V-I".to_string(),
            step_ms: 750,
            out: Some(PathBuf::from("/tmp/chords.wav")),
            verify: true,
        })
    );
}

#[test]
fn live_line_check_collects_every_line_in_order() {
    assert_eq!(
        parse_cli_from([
            "cmrt",
            "live-line-check",
            "--step-ms",
            "300",
            "--offline",
            "--out",
            "/tmp/lines.wav",
            "{\"patch\": \"a.fxp:\"} c1",
            "d1",
        ])
        .unwrap(),
        CliAction::LiveLineCheck(LiveLineCheckRequest {
            config: None,
            lines: vec!["{\"patch\": \"a.fxp:\"} c1".to_string(), "d1".to_string()],
            step_ms: 300,
            out: Some(PathBuf::from("/tmp/lines.wav")),
            offline: true,
            fade_previous_ms: None,
            residual: None,
        })
    );
}

#[test]
fn live_line_check_takes_the_fadeout_and_the_residual_reference() {
    assert_eq!(
        parse_cli_from([
            "cmrt",
            "live-line-check",
            "--fade-previous-ms",
            "50",
            "--residual-reference",
            "/tmp/alone.wav",
            "--residual-notch-note",
            "84",
            "c1",
            "d1",
        ])
        .unwrap(),
        CliAction::LiveLineCheck(LiveLineCheckRequest {
            config: None,
            lines: vec!["c1".to_string(), "d1".to_string()],
            step_ms: 1000,
            out: None,
            offline: false,
            fade_previous_ms: Some(50),
            residual: Some(ResidualRequest {
                reference: PathBuf::from("/tmp/alone.wav"),
                notch_note: 84,
            }),
        })
    );
    assert!(parse_cli_from([
        "cmrt",
        "live-line-check",
        "--residual-reference",
        "/tmp/alone.wav",
        "c1",
    ])
    .is_err());
}

#[test]
fn inspect_bass_voicing_collects_every_progression_set() {
    assert_eq!(
        parse_cli_from([
            "cmrt",
            "inspect-bass-voicing",
            "--key",
            "Key=G",
            "I-IV-V-I",
            "VIm-IV-I-V",
        ])
        .unwrap(),
        CliAction::InspectBassVoicing(BassVoicingInspectRequest {
            key: "Key=G".to_string(),
            progressions: vec!["I-IV-V-I".to_string(), "VIm-IV-I-V".to_string()],
        })
    );
}

#[test]
fn render_mml_rejects_plugin_with_explicit_patch() {
    assert!(parse_cli_from([
        "cmrt",
        "render-mml",
        "--plugin",
        "Floe",
        "--patch",
        "Harp.floe-preset",
    ])
    .is_err());
}

/// `render-mml` という文字列が MML として再生されないこと。
#[test]
fn render_mml_subcommand_takes_precedence_over_cli_mml_mode() {
    assert_ne!(
        parse_cli_from(["cmrt", "render-mml"]).unwrap(),
        CliAction::CliMml("render-mml".to_string())
    );
}

#[test]
fn check_subcommand_takes_precedence_over_cli_mml_mode() {
    assert_ne!(
        parse_cli_from(["cmrt", "check"]).unwrap(),
        CliAction::CliMml("check".to_string())
    );
}

#[test]
fn cli_mml_mode_still_accepts_regular_positional_argument() {
    assert_eq!(
        parse_cli_from(["cmrt", "cde"]).unwrap(),
        CliAction::CliMml("cde".to_string())
    );
}

#[test]
fn server_flag_uses_default_port_when_value_is_omitted() {
    assert_eq!(
        parse_cli_from(["cmrt", "--server"]).unwrap(),
        CliAction::Server(server::DEFAULT_PORT)
    );
}

#[test]
fn shutdown_flag_uses_default_port_when_value_is_omitted() {
    assert_eq!(
        parse_cli_from(["cmrt", "--shutdown"]).unwrap(),
        CliAction::Shutdown(server::DEFAULT_PORT)
    );
}

#[test]
fn deprecated_mml_flag_returns_guidance() {
    let err = parse_cli_from(["cmrt", "--mml", "cde"]).unwrap_err();

    assert!(err
        .to_string()
        .contains("`--mml` オプションは廃止されました。`cmrt <mml>` の形式で指定してください。"));
}

#[test]
fn deprecated_mml_flag_without_value_returns_same_guidance() {
    let err = parse_cli_from(["cmrt", "--mml"]).unwrap_err();

    assert!(err
        .to_string()
        .contains("`--mml` オプションは廃止されました。`cmrt <mml>` の形式で指定してください。"));
}

#[test]
fn top_level_help_uses_runtime_default_port() {
    match parse_cli_from(["cmrt", "--help"]).unwrap() {
        CliAction::Help(help) => assert!(help.contains(&format!(
            "curl -X POST http://127.0.0.1:{}/ --data 'cde'",
            server::DEFAULT_PORT
        ))),
        other => panic!("expected help action, got {other:?}"),
    }
}

#[test]
fn subcommand_help_is_preserved() {
    match parse_cli_from(["cmrt", "update", "--help"]).unwrap() {
        CliAction::Help(help) => {
            assert!(help.contains("Usage: cmrt update"));
            assert!(help.contains("アップデートを実行"));
        }
        other => panic!("expected help action, got {other:?}"),
    }
}

#[test]
fn check_subcommand_help_is_preserved() {
    match parse_cli_from(["cmrt", "check", "--help"]).unwrap() {
        CliAction::Help(help) => {
            assert!(help.contains("Usage: cmrt check"));
            assert!(help.contains("ビルド時コミットと remote main を比較"));
        }
        other => panic!("expected help action, got {other:?}"),
    }
}

#[test]
fn guitar_articulation_events_takes_an_mml_with_rules_or_the_last_played() {
    assert_eq!(
        parse_cli_from([
            "cmrt",
            "guitar-articulation-events",
            "--rules",
            r#"{"rows":["economy_picking"]}"#,
            "l16cde",
        ])
        .unwrap(),
        CliAction::GuitarArticulationEvents(GuitarArticulationEventsRequest {
            last_played: false,
            compare_previous: false,
            rules: Some(r#"{"rows":["economy_picking"]}"#.to_string()),
            mml: Some("l16cde".to_string()),
        })
    );
    assert_eq!(
        parse_cli_from(["cmrt", "guitar-articulation-events", "--last-played"]).unwrap(),
        CliAction::GuitarArticulationEvents(GuitarArticulationEventsRequest {
            last_played: true,
            compare_previous: false,
            rules: None,
            mml: None,
        })
    );
    assert_eq!(
        parse_cli_from(["cmrt", "guitar-articulation-events", "--compare-previous"]).unwrap(),
        CliAction::GuitarArticulationEvents(GuitarArticulationEventsRequest {
            last_played: false,
            compare_previous: true,
            rules: None,
            mml: None,
        })
    );
    assert!(parse_cli_from(["cmrt", "guitar-articulation-events"]).is_err());
    assert!(
        parse_cli_from(["cmrt", "guitar-articulation-events", "--last-played", "cde"]).is_err()
    );
}
