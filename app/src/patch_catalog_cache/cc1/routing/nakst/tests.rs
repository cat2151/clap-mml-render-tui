use super::super::*;
use super::*;
use cmrt_core::PatchBase;

/// 0 で埋めた `len` byte に header と parameter の値を書いた state。
fn state(len: usize, parameters: &[(usize, f32)]) -> Vec<u8> {
    let mut state = vec![0; len];
    state[0..4].copy_from_slice(&16120_u32.to_le_bytes());
    state[12..16].copy_from_slice(&24_u32.to_le_bytes());
    for (id, value) in parameters {
        state[124 + 4 * id..][..4].copy_from_slice(&value.to_le_bytes());
    }
    state
}

/// CC1 を Matrix の 1 行目で `destination` へ、LFO 1 を音程 `ALTITUDE_PITCH` へつないだ state。
fn altitude_state(destination: Option<usize>) -> Vec<u8> {
    let number = |id: usize| (id + 1) as f32;
    state(
        22745,
        &[
            (185, 12.0),
            (192, destination.map_or(0.0, number)),
            (213, 1.0),
            (442, number(ALTITUDE_PITCH)),
            (454, 1.0),
        ],
    )
}

/// [`altitude_state`] と同じ接続の Apricot の state。
fn apricot_state(destination: Option<usize>) -> Vec<u8> {
    let number = |id: usize| (id + 1) as f32 / 65536.0;
    state(
        16133,
        &[
            (92, 6.0 / 65536.0),
            (96, destination.map_or(0.0, number)),
            (104, 1.0),
            (79, number(APRICOT_PITCH)),
            (81, 1.0),
        ],
    )
}

const ALTITUDE_PITCH: usize = 55;
const APRICOT_PITCH: usize = 14;

#[test]
fn each_connection_becomes_a_classification_with_its_destination_in_the_evidence() {
    use RoutingClassification::*;
    const ALTITUDE_CUTOFF: usize = 7;
    const ALTITUDE_LFO_1: usize = 418;
    const APRICOT_CUTOFF: usize = 39;
    const APRICOT_LFO_1: usize = 74;
    type State = fn(Option<usize>) -> Vec<u8>;
    for (synth, state, [cutoff, lfo, pitch]) in [
        (
            Synth::Altitude,
            altitude_state as State,
            [ALTITUDE_CUTOFF, ALTITUDE_LFO_1, ALTITUDE_PITCH],
        ),
        (
            Synth::Apricot,
            apricot_state,
            [APRICOT_CUTOFF, APRICOT_LFO_1, APRICOT_PITCH],
        ),
    ] {
        for (destination, expected) in [
            (None, Unconnected),
            (Some(cutoff), NonPitchRouting),
            (Some(lfo), Vibrato),
            (Some(pitch), FixedPitchChange),
        ] {
            let (found, evidence) = synth.inspect(&state(destination)).unwrap();
            assert_eq!(
                std::mem::discriminant(&found),
                std::mem::discriminant(&expected),
                "{synth:?} {destination:?}: {found:?}"
            );
            let ids = destination.map_or("{}".to_string(), |id| format!("{{{id}}}"));
            assert!(evidence.contains(&ids), "{evidence}");
        }
    }
}

#[test]
fn an_unreadable_state_is_not_classified() {
    assert!(Synth::Altitude.inspect(&altitude_state(None)[1..]).is_err());
    assert!(Synth::Altitude.inspect(&apricot_state(None)).is_err());
    assert!(Synth::Apricot.inspect(&apricot_state(None)[1..]).is_err());
    assert!(Synth::Apricot.inspect(&altitude_state(None)).is_err());
}

#[test]
fn only_the_verified_version_is_read() {
    verified_synth(ALTITUDE, "1.6.9").unwrap();
    verified_synth(APRICOT, "1.1.34").unwrap();
    for (id, versions) in [
        (ALTITUDE, ["1.6.8", "1.6.10", "1.1.34", ""]),
        (APRICOT, ["1.1.33", "1.1.35", "1.6.9", ""]),
    ] {
        for version in versions {
            assert!(verified_synth(id, version).is_err(), "{id} {version}");
        }
    }
}

/// `observe` の Err は音の比較へ回る合図。
fn assert_installed_is_read_only_as_the_verified_version(
    env: &str,
    name: &str,
    id: &str,
    version: &str,
) {
    let bundle = std::env::var(env).unwrap_or_else(|_| panic!("{env}"));
    let entry = cmrt_core::load_entry(&bundle).unwrap();
    let info = AudioPluginInfo::new(name, bundle.clone(), Some(id.into()), PatchBase::default());
    let folder = match id {
        ALTITUDE => "Factory Hard Leads",
        _ => "Factory Leads",
    };
    let patch = format!("{bundle}/patches/{folder}/LD Constant.synthpatch");

    let observation = Inspector::new(id, version, &info, &entry)
        .observe(&patch)
        .unwrap();
    assert!(
        matches!(
            &observation,
            Observation::Routing {
                classification: RoutingClassification::Vibrato,
                ..
            }
        ),
        "{observation:?}"
    );
    assert!(Inspector::new(id, "1.7.0", &info, &entry)
        .observe(&patch)
        .is_err());
}

#[test]
#[ignore = "実 Altitude CLAP が必要（CMRT_TEST_ALTITUDE_CLAP）"]
fn the_installed_altitude_is_read_only_as_the_verified_version() {
    assert_installed_is_read_only_as_the_verified_version(
        "CMRT_TEST_ALTITUDE_CLAP",
        "Altitude",
        ALTITUDE,
        ALTITUDE_STATE_VERSION,
    );
}

#[test]
#[ignore = "実 Apricot CLAP が必要（CMRT_TEST_APRICOT_CLAP）"]
fn the_installed_apricot_is_read_only_as_the_verified_version() {
    assert_installed_is_read_only_as_the_verified_version(
        "CMRT_TEST_APRICOT_CLAP",
        "Apricot",
        APRICOT,
        APRICOT_STATE_VERSION,
    );
}
