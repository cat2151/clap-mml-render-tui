use super::*;

fn state(pitch: &str, amp: &str, eg: &str) -> String {
    format!(
        r#"<root version="1.1.0"><parameters><PARAM id="modWheel" value="99.0"/><PARAM id="modWheelPitch" value="{pitch}"/><PARAM id="modWheelAmp" value="{amp}"/><PARAM id="modWheelEgBias" value="{eg}"/></parameters><profile/></root>"#
    )
}

#[test]
fn the_wheel_is_unconnected_only_while_every_destination_is_off() {
    assert_eq!(
        wheel_without_cc1(&state("0.0", "0.0", "0.0")).unwrap(),
        "modWheelPitch=0.0, modWheelAmp=0.0, modWheelEgBias=0.0"
    );
    for (pitch, amp, eg) in [
        ("1.0", "0.0", "0.0"),
        ("0.0", "1.0", "0.0"),
        ("0.0", "0.0", "1.0"),
    ] {
        assert!(wheel_without_cc1(&state(pitch, amp, eg)).is_err());
    }
}

#[test]
fn a_state_without_the_wheel_parameters_is_not_read_as_unconnected() {
    assert!(wheel_without_cc1(r#"<dexedState wheelMod="0 0 0 0"/>"#).is_err());
    assert!(wheel_without_cc1("<root><parameters/></root>").is_err());
}
