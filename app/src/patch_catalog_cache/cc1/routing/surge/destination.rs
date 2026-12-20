//! Surge XT の parameter が、変調の行き先として何を動かすか。
//!
//! osc と effect の `param` は種類ごとに意味が違う。実機で確かめた組だけを分け、ほかは `None` にする。

use std::collections::HashMap;

/// 変調元の番号（本体の `modsources`）。
const AMP_ENVELOPE: u32 = 15;
const FIRST_LFO: u32 = 17;
/// `filter*_type` の comb filter（正負の 2 種）。
const COMB_FILTERS: [&str; 2] = ["8", "25"];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Destination {
    Pitch,
    /// 音程を揺らす処理の、揺れの速さか深さ。
    PitchWobble,
    /// LFO か envelope の形。中身は変調元の番号。
    Modulator(u32),
    /// comb filter の共鳴する高さ。管楽器や弦を模した音色では音程になり、ほかの音色では音色の変化に留まる。
    CombTuning,
    Other,
}

/// `name` は XML の parameter 名、`values` は全 parameter の保存値。
pub(super) fn of(name: &str, values: &HashMap<&str, &str>) -> Option<Destination> {
    use Destination::*;
    let in_scene = name
        .strip_prefix("a_")
        .or_else(|| name.strip_prefix("b_"))
        .unwrap_or(name);
    if let Some((number, _)) = numbered(in_scene, "lfo") {
        return Some(Modulator(FIRST_LFO + number));
    }
    if let Some((number, _)) = numbered(in_scene, "env") {
        return Some(Modulator(AMP_ENVELOPE + number.checked_sub(1)?));
    }
    // `osc1_param3` の種類は `osc1_type`、`fx1_p3` の種類は `fx1_type` にある。
    let kind_and_index = |separator: &str| -> Option<(u32, u32)> {
        let (unit, index) = name.split_once(separator)?;
        let kind = values.get(format!("{unit}_type").as_str())?;
        Some((kind.parse().ok()?, index.parse().ok()?))
    };
    match in_scene {
        "pitch" | "osc1_pitch" | "osc2_pitch" | "osc3_pitch" => return Some(Pitch),
        "drift" => return Some(PitchWobble),
        // FM を深くしても、鳴らす側の osc の平均の周波数は動かない。glide は音程の着地点を変えない。
        "fm_depth" | "portamento" | "volume" | "vca_level" | "pan" | "pan2" | "ws_drive"
        | "lowcut" | "feedback" | "f_balance" | "noisecol" => return Some(Other),
        _ => {}
    }
    if numbered(in_scene, "osc").is_some() {
        return oscillator(kind_and_index("_param")?);
    }
    if numbered(in_scene, "fx").is_some() {
        return effect(kind_and_index("_p")?);
    }
    if let Some((unit, "cutoff" | "envmod" | "keytrack")) = name.rsplit_once('_') {
        let kind = values.get(format!("{unit}_type").as_str());
        if kind.is_some_and(|kind| COMB_FILTERS.contains(kind)) {
            return Some(CombTuning);
        }
    }
    ["filter1_", "filter2_", "level_", "send_fx_", "volume_FX"]
        .iter()
        .any(|prefix| in_scene.starts_with(prefix))
        .then_some(Other)
}

/// `lfo11_rate` を `("lfo")` で `(11, "rate")` に分ける。
fn numbered<'a>(name: &'a str, prefix: &str) -> Option<(u32, &'a str)> {
    let (number, rest) = name.strip_prefix(prefix)?.split_once('_')?;
    Some((number.parse().ok()?, rest))
}

/// 1 周期の長さを変えない物は音程に数えない。Sync と formant は周期の中の波形だけ、Unison Detune は
/// 平均の音程を保って voice を広げるだけ、Sub Mix は 1 octave 下の音を混ぜるだけ。
fn oscillator((kind, parameter): (u32, u32)) -> Option<Destination> {
    use Destination::*;
    match (kind, parameter) {
        // Classic・Sine・Wavetable・S&H Noise・Window・Modern・Alias
        (0..=3 | 7 | 8 | 11, 0..=5) => Some(Other),
        // FM3 の変調側の比と周波数。倍音の並びがずれ、聞こえる音程が動く。
        (5, 1 | 3 | 5) => Some(Pitch),
        // FM3・FM2 の変調の深さと feedback
        (5, 0 | 2 | 4 | 6) | (6, 0 | 2 | 6) => Some(Other),
        _ => None,
    }
}

/// 原音に混ぜた音だけが揺れる delay と chorus は音程に数えない。
fn effect((kind, parameter): (u32, u32)) -> Option<Destination> {
    use Destination::*;
    match (kind, parameter) {
        // Rotary Speaker の Horn Rate と Doppler
        (4, 0 | 1) => Some(PitchWobble),
        // Frequency Shifter の Left と Right
        (7, 0 | 1) => Some(Pitch),
        // Off・Delay・Reverb 1・Phaser・Rotary Speaker・Distortion・EQ・Frequency Shifter・
        // Conditioner・Chorus・Reverb 2・Graphic EQ・Resonator
        (0..=9 | 11 | 16 | 17, _) => Some(Other),
        _ => None,
    }
}
