//! 演奏鍵の配置と、奏法ごとの録音。

use std::path::PathBuf;

use crate::knobs::{
    KnobSet, CLOSED_HAT, CLOSED_HAT_DECAY_CC, CRASH, HIGH_TOM, KICK, LOW_TOM, MID_TOM, RIDE, SNARE,
};

const ACCENTS: [u8; 11] = [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100];

pub(super) const SHUFFLE_CC: u8 = 20;
pub(super) const FLAM_CC: u8 = 21;
const SHUFFLE_COUNT: usize = 7;
const FLAM_COUNT: usize = 8;

struct Articulation {
    key: u8,
    label: &'static str,
    source_key: u8,
    samples: SampleSelection,
}

impl Articulation {
    const fn new(key: u8, label: &'static str, source_key: u8, samples: SampleSelection) -> Self {
        Self {
            key,
            label,
            source_key,
            samples,
        }
    }
}

#[derive(Clone, Copy)]
enum SampleSelection {
    OpenHatShuffle,
    RoundRobin {
        stem: &'static str,
        count: usize,
    },
    ControlChange {
        cc: u8,
        prefix: &'static str,
        suffix: &'static str,
        count: usize,
    },
}

const fn flam(prefix: &'static str, suffix: &'static str) -> SampleSelection {
    SampleSelection::ControlChange {
        cc: FLAM_CC,
        prefix,
        suffix,
        count: FLAM_COUNT,
    }
}

const ARTICULATIONS: [Articulation; 10] = [
    Articulation::new(
        52,
        "Kick Flam",
        36,
        flam("BassDrum909-Flam", "-Tune100-Attack100-Decay100.wav"),
    ),
    Articulation::new(
        53,
        "Snare Flam",
        38,
        flam("Snare909-flam", "-Tune050-Tone100-Decay100.wav"),
    ),
    Articulation::new(
        54,
        "Low Tom Flam",
        41,
        flam("LowTom-flam", "-Tune050-Decay100.wav"),
    ),
    Articulation::new(
        55,
        "Mid Tom Flam",
        45,
        flam("MidTom-flam", "-Tune050-Decay100.wav"),
    ),
    Articulation::new(
        56,
        "High Tom Flam",
        50,
        flam("HiTom-flam", "-Tune050-Decay100.wav"),
    ),
    Articulation::new(
        57,
        "Snare + Clap",
        38,
        SampleSelection::RoundRobin {
            stem: "Snare909-and-Clap909-shot",
            count: 8,
        },
    ),
    Articulation::new(
        58,
        "Rim Shot (Shot)",
        37,
        SampleSelection::RoundRobin {
            stem: "RimShot909-shot",
            count: 10,
        },
    ),
    Articulation::new(
        59,
        "Hand Clap (Shot)",
        39,
        SampleSelection::RoundRobin {
            stem: "HandClap909-shot",
            count: 8,
        },
    ),
    Articulation::new(
        60,
        "Rim Shot Shuffle",
        37,
        SampleSelection::ControlChange {
            cc: SHUFFLE_CC,
            prefix: "RimShot909-shuffle",
            suffix: "-112BPM.wav",
            count: SHUFFLE_COUNT,
        },
    ),
    Articulation::new(61, "Open Hat Shuffle", 46, SampleSelection::OpenHatShuffle),
];

pub(super) fn note_labels() -> impl Iterator<Item = (u8, &'static str)> {
    VOICES
        .iter()
        .map(|voice| (voice.key, voice.label))
        .chain(ARTICULATIONS.iter().map(|art| (art.key, art.label)))
}

pub(super) struct Layer {
    pub low: usize,
    pub high: usize,
    pub sample: PathBuf,
    pub cc_ranges: Vec<CcRange>,
}

#[derive(Clone)]
pub(super) struct CcRange {
    pub cc: u8,
    pub low: usize,
    pub high: usize,
}

impl CcRange {
    pub fn for_step(cc: u8, index: usize, count: usize) -> Self {
        Self {
            cc,
            low: index * 128 / count,
            high: (index + 1) * 128 / count - 1,
        }
    }
}

pub(super) struct Group {
    pub key: u8,
    pub voice: &'static Voice,
    pub layers: Vec<Layer>,
    pub round_robin: bool,
    pub velocity_gain: bool,
}

pub(super) fn control_changes() -> impl Iterator<Item = (u8, &'static str, u8)> {
    [
        (SHUFFLE_CC, "Shuffle Mode", 0),
        (FLAM_CC, "Flam Interval", 0),
    ]
    .into_iter()
    .chain(
        VOICES
            .iter()
            .filter_map(|voice| voice.knobs)
            .flat_map(|set| set.knobs)
            .map(|knob| (knob.cc, knob.label, knob.default)),
    )
}

pub(super) fn groups() -> Vec<Group> {
    let mut groups = Vec::new();
    for voice in &VOICES {
        let mut accent_ranges = Vec::new();
        if let Some(knobs) = voice.knobs {
            let mut layers = Vec::new();
            for (name, cc_ranges) in knobs.samples() {
                // 初期値と同じ録音を指す範囲には、実録の Accent レイヤーを割り当てる。
                if cc_ranges.iter().zip(knobs.knobs).all(|(range, knob)| {
                    (range.low..=range.high).contains(&usize::from(knob.default))
                }) {
                    accent_ranges = cc_ranges;
                } else {
                    layers.push(voice.layer(&name, cc_ranges));
                }
            }
            groups.push(Group {
                key: voice.key,
                voice,
                layers,
                round_robin: false,
                velocity_gain: true,
            });
        }
        groups.push(Group {
            key: voice.key,
            voice,
            layers: voice.accent_layers(&accent_ranges).collect(),
            round_robin: false,
            velocity_gain: false,
        });
    }
    groups.extend(ARTICULATIONS.iter().map(articulation_group));
    groups
}

fn articulation_group(art: &Articulation) -> Group {
    let voice = VOICES
        .iter()
        .find(|voice| voice.key == art.source_key)
        .unwrap();
    let layers = match art.samples {
        SampleSelection::OpenHatShuffle => (0..SHUFFLE_COUNT)
            .flat_map(|shuffle| {
                [0, 100].into_iter().enumerate().map(move |(index, decay)| {
                    let number = shuffle + 1;
                    voice.layer(
                        &format!("OpenHat-Dec100-cut-ClosedHat-Dec{decay:03}-Shuffle{number}.wav"),
                        vec![
                            CcRange::for_step(SHUFFLE_CC, shuffle, SHUFFLE_COUNT),
                            CcRange::for_step(CLOSED_HAT_DECAY_CC, index, 2),
                        ],
                    )
                })
            })
            .collect(),
        SampleSelection::RoundRobin { stem, count } => (1..=count)
            .map(|position| voice.layer(&format!("{stem}{position}.wav"), Vec::new()))
            .collect(),
        SampleSelection::ControlChange {
            cc,
            prefix,
            suffix,
            count,
        } => (0..count)
            .map(|index| {
                let number = index + 1;
                voice.layer(
                    &format!("{prefix}{number}{suffix}"),
                    vec![CcRange::for_step(cc, index, count)],
                )
            })
            .collect(),
    };
    Group {
        key: art.key,
        voice,
        layers,
        round_robin: matches!(art.samples, SampleSelection::RoundRobin { .. }),
        velocity_gain: false,
    }
}

pub(super) struct Voice {
    pub key: u8,
    pub label: &'static str,
    accent: AccentSeries,
    knobs: Option<&'static KnobSet>,
    pub choke_group: Option<u8>,
    pub off_by: Option<u8>,
}

struct AccentSeries {
    directory: &'static str,
    stem: &'static str,
    settings: &'static str,
}

impl Voice {
    const fn with_knobs(mut self, knobs: &'static KnobSet) -> Self {
        self.knobs = Some(knobs);
        self
    }

    fn layer(&self, name: &str, cc_ranges: Vec<CcRange>) -> Layer {
        Layer {
            low: 1,
            high: 127,
            sample: PathBuf::from(self.accent.directory).join(name),
            cc_ranges,
        }
    }

    fn accent_layers<'a>(&'a self, cc_ranges: &'a [CcRange]) -> impl Iterator<Item = Layer> + 'a {
        ACCENTS.into_iter().enumerate().map(move |(index, accent)| {
            let (low, high) = velocity_range(index);
            Layer {
                low,
                high,
                sample: PathBuf::from(self.accent.directory).join(format!(
                    "{}-accent{accent:03}{}.wav",
                    self.accent.stem, self.accent.settings
                )),
                cc_ranges: cc_ranges.to_vec(),
            }
        })
    }
}

const fn voice(
    key: u8,
    label: &'static str,
    directory: &'static str,
    stem: &'static str,
    settings: &'static str,
) -> Voice {
    Voice {
        key,
        label,
        accent: AccentSeries {
            directory,
            stem,
            settings,
        },
        knobs: None,
        choke_group: None,
        off_by: None,
    }
}

const CLOSED_HAT_GROUP: u8 = 1;
const OPEN_HAT_GROUP: u8 = 2;

pub(super) const VOICES: [Voice; 11] = [
    voice(
        36,
        "Kick",
        "BassDrum",
        "BassDrum909",
        "-tune100-attack100-decay100",
    )
    .with_knobs(&KICK),
    voice(37, "Rim Shot", "RimShot", "RimShot909", ""),
    voice(
        38,
        "Snare",
        "SnareDrum",
        "Snare909",
        "-tune050-tone100-snappy100",
    )
    .with_knobs(&SNARE),
    voice(39, "Hand Clap", "HandClap", "HandClap909", ""),
    voice(41, "Low Tom", "LowTom", "LowTom", "-tune050-decay100").with_knobs(&LOW_TOM),
    Voice {
        choke_group: Some(CLOSED_HAT_GROUP),
        ..voice(42, "Closed Hat", "ClosedHat", "ClosedHat", "-decay100").with_knobs(&CLOSED_HAT)
    },
    voice(45, "Mid Tom", "MidTom", "MidTom", "-tune050-decay100").with_knobs(&MID_TOM),
    Voice {
        // Sforzando で片方向に発音を止めるため、両方に異なる非ゼロの group を割り当てる。
        choke_group: Some(OPEN_HAT_GROUP),
        off_by: Some(CLOSED_HAT_GROUP),
        ..voice(46, "Open Hat", "OpenHat", "OpenHat", "-decay100")
    },
    voice(49, "Crash", "Crash", "Crash", "-tune050").with_knobs(&CRASH),
    voice(50, "High Tom", "HiTom", "HiTom", "-tune050-decay100").with_knobs(&HIGH_TOM),
    voice(51, "Ride", "Ride", "Ride909", "-tune050").with_knobs(&RIDE),
];

/// 1–127 を 11 等分し、端数をならして各 region の両端を求める。
fn velocity_range(layer: usize) -> (usize, usize) {
    let boundary = |index| (index * 127 + ACCENTS.len() / 2) / ACCENTS.len();
    (boundary(layer) + 1, boundary(layer + 1))
}
