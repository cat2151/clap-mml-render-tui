use std::fmt::Write;

use crate::kit::CcRange;

pub(super) struct Knob {
    pub cc: u8,
    pub label: &'static str,
    pub default: u8,
    parameter: &'static str,
}

pub(super) struct KnobSet {
    stem: &'static str,
    steps: usize,
    pub knobs: &'static [Knob],
}

pub(super) const KICK: KnobSet = KnobSet {
    stem: "BassDrum909",
    steps: 5,
    knobs: &[
        knob(22, "Kick Tune", 127, "tune"),
        knob(23, "Kick Attack", 127, "attack"),
        knob(24, "Kick Decay", 127, "decay"),
    ],
};

pub(super) const SNARE: KnobSet = KnobSet {
    stem: "SnareDrum909",
    steps: 5,
    knobs: &[
        knob(25, "Snare Tune", 64, "tune"),
        knob(26, "Snare Tone", 127, "tone"),
        knob(27, "Snare Snappy", 127, "snappy"),
    ],
};

pub(super) const LOW_TOM: KnobSet = KnobSet {
    stem: "LowTom909",
    steps: 11,
    knobs: &[
        knob(28, "Low Tom Tune", 64, "tune"),
        knob(29, "Low Tom Decay", 127, "decay"),
    ],
};

pub(super) const MID_TOM: KnobSet = KnobSet {
    stem: "MidTom909",
    steps: 11,
    knobs: &[
        knob(30, "Mid Tom Tune", 64, "tune"),
        knob(31, "Mid Tom Decay", 127, "decay"),
    ],
};

pub(super) const HIGH_TOM: KnobSet = KnobSet {
    stem: "HiTom909",
    steps: 11,
    knobs: &[
        knob(102, "High Tom Tune", 64, "tune"),
        knob(103, "High Tom Decay", 127, "decay"),
    ],
};

pub(super) const CLOSED_HAT_DECAY_CC: u8 = 104;
pub(super) const CLOSED_HAT: KnobSet = KnobSet {
    stem: "ClosedHat909",
    steps: 5,
    knobs: &[knob(CLOSED_HAT_DECAY_CC, "Closed Hat Decay", 127, "decay")],
};

pub(super) const CRASH: KnobSet = KnobSet {
    stem: "Crash909",
    steps: 11,
    knobs: &[knob(105, "Crash Tune", 64, "tune")],
};

pub(super) const RIDE: KnobSet = KnobSet {
    stem: "Ride909",
    steps: 11,
    knobs: &[knob(106, "Ride Tune", 64, "tune")],
};

const fn knob(cc: u8, label: &'static str, default: u8, parameter: &'static str) -> Knob {
    Knob {
        cc,
        label,
        default,
        parameter,
    }
}

impl KnobSet {
    pub fn samples(&self) -> impl Iterator<Item = (String, Vec<CcRange>)> + '_ {
        let combinations = self.steps.pow(self.knobs.len() as u32);
        (0..combinations).map(move |combination| {
            let mut name = self.stem.to_owned();
            let mut stride = combinations;
            let ranges = self
                .knobs
                .iter()
                .map(|knob| {
                    stride /= self.steps;
                    let index = combination / stride % self.steps;
                    let position = index * 100 / (self.steps - 1);
                    write!(
                        name,
                        "-{parameter}{position:03}",
                        parameter = knob.parameter
                    )
                    .unwrap();
                    CcRange::for_step(knob.cc, index, self.steps)
                })
                .collect();
            name.push_str(".wav");
            (name, ranges)
        })
    }
}
