use super::*;

/// CC1 を Op 1 の `target` へつなぎ、Op 1 の LFO が周波数比を揺らす音色。
fn patch(target: u32) -> String {
    let parameters: String = [(1501, 1), (1503, 1), (1650, 201), (1651, 1), (1660, target)]
        .map(|(id, value)| format!("<p id=\"{id}\" v=\"{value}.000000\" />"))
        .concat();
    format!("<patch id=\"org.baconpaul.six-sines\"><params>{parameters}</params></patch>")
}

#[test]
fn each_connection_becomes_a_classification_with_its_destination_in_the_evidence() {
    use RoutingClassification::*;
    for (target, shown, expected) in [
        (0, "[]", Unconnected),
        (18, "[Op 1:18]", NonPitchRouting),
        (50, "[Op 1:50]", Vibrato),
        (10, "[Op 1:10]", FixedPitchChange),
    ] {
        let (found, evidence) = inspect(patch(target).as_bytes()).unwrap();
        assert_eq!(
            std::mem::discriminant(&found),
            std::mem::discriminant(&expected),
            "{target}: {found:?}"
        );
        assert!(evidence.contains(shown), "{evidence}");
    }
}

#[test]
fn an_unreadable_patch_is_not_classified() {
    assert!(inspect(b"<patch id=\"other\"><params/></patch>").is_err());
}

#[test]
fn only_the_verified_version_is_read() {
    ensure_verified("1.2.0.18ecb36").unwrap();
    for version in ["1.2.0", "1.2.1", ""] {
        assert!(ensure_verified(version).is_err(), "{version}");
    }
}
