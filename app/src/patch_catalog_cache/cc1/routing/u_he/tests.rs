use super::super::*;
use super::*;

/// CC1 を matrix の 1 行目で `target` へ、LFO 1 を osc 1 の音程へつないだ TyrellN6 の音色。
fn patch(target: &str) -> String {
    let lfo = "DMS1=0\nDMD1=0.00\nFMS1=0\nFMD1=0.00\n";
    format!(
        "#AM=TyrellN6\n#ms=none\n#ms=ModWhl\n#ms=ADSR1\n#ms=ADSR2\n#ms=LFO1\n#ms=LFO2\n\
         #cm=PCore\nMMT1={target}\nMMS1=1\nMMD1=50.00\nMMVS1=0\nMMVD1=0.00\n\
         MMT2=none:assigned\nMMS2=0\nMMD2=0.00\nMMVS2=0\nMMVD2=0.00\n\
         #cm=LFO1\n{lfo}#cm=LFO2\n{lfo}\
         #cm=Tyrell\nTMSrc1=4\nTMDpt1=1.00\nTMSrc2=0\nTMDpt2=0.00\nPWSrc=0\nPWDpt=0.00\n\
         FMSrc1=0\nFMDpt1=0.00\nFMSrc2=0\nFMDpt2=0.00\nVtoD=0.00\nARDest=0\nARDpt=0.00\nARMod=0\n\
         // Section for ugly compressed binary Data\n"
    )
}

#[test]
fn each_connection_becomes_a_classification_with_its_destination_in_the_evidence() {
    use RoutingClassification::*;
    for (target, shown, expected) in [
        ("none:assigned", "[]", Unconnected),
        ("Tyrell:Cutoff", "[Tyrell:Cutoff]", NonPitchRouting),
        ("LFO1:Rate", "[LFO1:Rate]", Vibrato),
        ("Tyrell:Tune2", "[Tyrell:Tune2]", FixedPitchChange),
    ] {
        let (found, evidence) = inspect("TyrellN6", patch(target).as_bytes()).unwrap();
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
    assert!(inspect("TyrellN6", b"#AM=TyrellN6\n").is_err());
    assert!(inspect("Zebralette3", patch("Tyrell:Cutoff").as_bytes()).is_err());
}

#[test]
fn only_the_verified_version_is_read() {
    for (id, product) in [(TYRELLN6, "TyrellN6"), (ZEBRALETTE3, "Zebralette3")] {
        assert_eq!(verified_product(id, "3.0.0").unwrap(), product);
        for version in ["2.0.0", "3.0.1", ""] {
            assert!(verified_product(id, version).is_err(), "{id} {version}");
        }
    }
}
