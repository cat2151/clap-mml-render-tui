use super::*;

/// CC1 につながる Custom modulator を `destination` へ、LFO 1 を音程へつないだ音色。
fn patch(destination: &str) -> String {
    let slots: String = (1..=16)
        .map(|number| {
            let (source, destination, depth) = match number {
                1 => ("CustomModulator1", destination, "50"),
                2 => ("LFO1", "Pitch", "5"),
                _ => ("---", "---", "0"),
            };
            format!(
                "<PARAM id=\"m_uModMatSrce{number}\" text=\"{source}\"/>\n\
                 <PARAM id=\"m_uModMatDest{number}\" text=\"{destination}\"/>\n\
                 <PARAM id=\"m_fModMatVal{number}\" text=\"{depth}\"/>\n"
            )
        })
        .collect();
    format!("<VASTvaporizer2>\n{slots}<chunkData>\n")
}

#[test]
fn each_connection_becomes_a_classification_with_its_destination_in_the_evidence() {
    use RoutingClassification::*;
    for (destination, shown, expected) in [
        ("---", "[]", Unconnected),
        ("Filter1Cutoff", "[Filter1Cutoff]", NonPitchRouting),
        ("LFO1Frequency", "[LFO1Frequency]", Vibrato),
        ("Pitch", "[Pitch]", FixedPitchChange),
    ] {
        let patch = VvpPatch::parse(&patch(destination)).unwrap();
        let (found, evidence) = inspect(&patch).unwrap();
        assert_eq!(
            std::mem::discriminant(&found),
            std::mem::discriminant(&expected),
            "{destination}: {found:?}"
        );
        assert!(evidence.contains(shown), "{evidence}");
    }
}

#[test]
fn only_the_verified_version_is_read() {
    ensure_verified_version("3.5.0").unwrap();
    for version in ["3.4.0", "3.5.1", ""] {
        assert!(ensure_verified(version).is_err(), "{version}");
    }
}
