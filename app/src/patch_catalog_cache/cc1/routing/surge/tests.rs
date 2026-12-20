use super::*;
use RoutingClassification::*;

fn inspect_revision(
    revision: u8,
    parameters: &str,
    extra: &str,
) -> Result<(RoutingClassification, String)> {
    let xml = format!(
        "<patch revision=\"{revision}\"><parameters>{parameters}</parameters>{extra}</patch>"
    );
    inspect(&Element::parse(xml.as_bytes()).unwrap())
}

fn classify(parameters: &[String]) -> Result<RoutingClassification> {
    inspect_revision(22, &parameters.concat(), "").map(|(classification, _)| classification)
}

fn route(source: u32, target: &str) -> String {
    with_attributes(source, target, "")
}

fn with_attributes(source: u32, target: &str, extra: &str) -> String {
    format!(
        "<{target} type=\"2\"><modrouting source=\"{source}\" depth=\"1.5\" {extra}/></{target}>"
    )
}

fn value(name: &str, value: u32) -> String {
    format!("<{name} type=\"0\" value=\"{value}\" />")
}

fn cc1(target: &str) -> String {
    route(MOD_WHEEL, target)
}

#[track_caller]
fn assert_class(parameters: &[String], expected: RoutingClassification) {
    assert_eq!(classify(parameters).unwrap(), expected);
}

#[test]
fn a_direct_route_is_classified_by_its_destination() {
    assert_class(&[], Unconnected);
    assert_class(&[cc1("a_osc1_pitch")], FixedPitchChange);
    assert_class(&[cc1("b_pitch"), cc1("b_filter2_cutoff")], FixedPitchChange);
    assert_class(&[cc1("a_drift")], Vibrato);
    for target in ["b_filter2_cutoff", "a_level_ring12", "a_fm_depth", "volume"] {
        assert_class(&[cc1(target)], NonPitchRouting);
    }
}

#[test]
fn routes_the_synth_ignores_are_not_connections() {
    let muted = with_attributes(MOD_WHEEL, "a_pitch", "muted=\"1\"");
    assert_class(&[muted], Unconnected);
    let on_an_integer = cc1("a_osc1_pitch").replace("type=\"2\"", "type=\"0\"");
    assert_class(&[on_an_integer], Unconnected);
    let without_depth = cc1("a_pitch").replace("depth=\"1.5\"", "depth=\"0\"");
    assert_class(&[without_depth], Unconnected);
    let on_old_volume = inspect_revision(20, &cc1("volume"), "").unwrap().0;
    assert_eq!(on_old_volume, Unconnected);
}

#[test]
fn a_modulator_counts_only_when_its_own_routes_reach_the_pitch() {
    let depth = cc1("a_lfo1_magnitude");
    let to = |source: u32, target: &str| [depth.clone(), route(source, target)];
    assert_class(std::slice::from_ref(&depth), NonPitchRouting);
    assert_class(&to(18, "a_osc1_pitch"), Vibrato);
    assert_class(&to(18, "a_filter1_cutoff"), NonPitchRouting);
    assert_class(&to(17, "a_osc1_pitch"), NonPitchRouting);
    assert_class(&to(18, "b_osc1_pitch"), NonPitchRouting);
}

#[test]
fn envelopes_and_chained_modulators_are_followed() {
    assert_class(&[cc1("a_env1_decay"), route(15, "a_pitch")], Vibrato);
    assert_class(&[cc1("a_env2_decay"), route(16, "a_pitch")], Vibrato);
    let chain = [
        cc1("a_lfo0_rate"),
        route(17, "a_lfo6_magnitude"),
        route(23, "a_lfo0_rate"),
    ];
    assert_class(&chain, NonPitchRouting);
    let reaching = [chain.concat(), route(23, "a_osc3_pitch")];
    assert_class(&reaching, Vibrato);
}

#[test]
fn a_global_destination_belongs_to_the_scene_of_its_source() {
    let shifter = value("fx1_type", 7);
    let from_scene = |scene: u8| {
        let shift = with_attributes(17, "fx1_p0", &format!("source_scene=\"{scene}\""));
        [shifter.clone(), cc1("b_lfo0_rate"), shift]
    };
    assert_class(&from_scene(1), Vibrato);
    assert_class(&from_scene(0), NonPitchRouting);
}

#[test]
fn numbered_parameters_depend_on_the_kind_of_their_unit() {
    let oscillator = |kind: u32, index: u32| {
        let parameter = format!("a_osc2_param{index}");
        classify(&[value("a_osc2_type", kind), cc1(&parameter)])
    };
    assert_eq!(oscillator(0, 4).unwrap(), NonPitchRouting);
    assert_eq!(oscillator(5, 1).unwrap(), FixedPitchChange);
    assert_eq!(oscillator(5, 0).unwrap(), NonPitchRouting);
    assert!(oscillator(10, 1).is_err(), "Twist の意味は engine で変わる");

    let effect = |kind: u32, index: u32| {
        let parameter = format!("fx3_p{index}");
        classify(&[value("fx3_type", kind), cc1(&parameter)])
    };
    assert_eq!(effect(2, 9).unwrap(), NonPitchRouting);
    assert_eq!(effect(4, 0).unwrap(), Vibrato);
    assert_eq!(effect(4, 7).unwrap(), NonPitchRouting);
    assert_eq!(effect(7, 0).unwrap(), FixedPitchChange);
    assert!(
        effect(14, 1).is_err(),
        "Airwindows の意味は中の種類で変わる"
    );
}

#[test]
fn an_unclassified_destination_does_not_hide_a_known_route_to_the_pitch() {
    let unknown = [value("fx1_type", 14), cc1("fx1_p1")].concat();
    assert_class(&[unknown.clone(), cc1("a_pitch")], FixedPitchChange);
    let through_lfo = [unknown.clone(), cc1("a_lfo0_rate"), route(17, "a_pitch")];
    assert_class(&through_lfo, Vibrato);
    let error = classify(&[unknown, cc1("a_pan")]).unwrap_err();
    assert!(error.to_string().contains("{\"fx1_p1\"}"), "{error}");
}

#[test]
fn a_modulated_comb_filter_is_left_to_the_audio() {
    let through_lfo = |filter: u32| {
        classify(&[
            value("a_filter1_type", filter),
            cc1("a_lfo5_magnitude"),
            route(22, "a_filter1_cutoff"),
        ])
    };
    assert_eq!(through_lfo(1).unwrap(), NonPitchRouting);
    assert!(through_lfo(8).is_err());
    let comb = value("a_filter1_type", 8);
    assert_class(&[comb, cc1("a_filter1_cutoff")], NonPitchRouting);
}

#[test]
fn forms_that_can_bypass_the_routes_are_not_classified() {
    for extra in [
        "<formulae><formula/></formulae>",
        "<dawExtraState><midictrl_map/></dawExtraState>",
    ] {
        assert!(inspect_revision(20, "", extra).is_err(), "{extra}");
    }
    assert!(inspect_revision(8, "", "").is_err());
}

/// play-server の `core-lib/src/render/tests/surge.rs` が、同じ音色の音程を実機で測る。
#[test]
#[ignore = "Surge XT の factory 音色が要る"]
fn factory_patches_have_the_class_their_sound_was_measured_with() {
    let root = std::path::PathBuf::from(std::env::var("PROGRAMDATA").unwrap()).join("Surge XT");
    for (patch, expected) in [
        ("patches_factory/Basses/FM Bass 5.fxp", FixedPitchChange),
        ("patches_factory/Leads/Probability.fxp", Vibrato),
        ("patches_3rdparty/TNMG/Basses/Rude Individual.fxp", Vibrato),
        (
            "patches_3rdparty/Jacky Ligon/Ambiance/Next Spring.fxp",
            Vibrato,
        ),
        (
            "patches_3rdparty/Giana Brotherz/FX/1 2 3 Auf Die.fxp",
            Vibrato,
        ),
        ("patches_factory/Basses/Piano Bass.fxp", NonPitchRouting),
        (
            "patches_3rdparty/Bluelight/Keys/Digi Piano.fxp",
            NonPitchRouting,
        ),
        (
            "patches_3rdparty/Giana Brotherz/Basses/Distorro.fxp",
            NonPitchRouting,
        ),
        (
            "patches_3rdparty/Dan Maurer/Synths/Big Brass.fxp",
            NonPitchRouting,
        ),
        (
            "patches_3rdparty/John Valentine/Brass/French Horn.fxp",
            NonPitchRouting,
        ),
    ] {
        assert_eq!(observe(&root.join(patch)).unwrap().0, expected, "{patch}");
    }
}
