use super::*;

#[test]
fn the_lookup_version_is_the_version_written_into_the_judgement() {
    // descriptor が build 識別子を含む OB-Xf は、判定に書く値と同じ。
    assert_eq!(
        assessed_version(OBXF_PLUGIN_ID, OBXF_VERSION, "X:/missing/OB-Xf.clap"),
        OBXF_VERSION
    );
    // 検証していない build は descriptor の値のまま（判定は接続を確認できない失敗になる）。
    assert_eq!(
        assessed_version(OBXF_PLUGIN_ID, "1.0.3", "X:/missing/OB-Xf.clap"),
        "1.0.3"
    );
    assert_eq!(
        assessed_version(
            "org.surge-synth-team.surge-xt",
            "1.3.4",
            "X:/missing/Surge XT.clap"
        ),
        "1.3.4"
    );
}
