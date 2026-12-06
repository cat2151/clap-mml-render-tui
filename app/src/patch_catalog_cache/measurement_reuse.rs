//! 計測データ（`measurement_store`）と `portable/` にある結果を使い、どちらにも無い行だけを測る。
//!
//! 計測データと `portable/` の両方にある行は計測データを採る。`portable/` にしか無い行は
//! 計測データへ追記してから使う。測った行も 1 行ずつ追記するので、中断しても次回は続きから測る。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;
use cmrt_tui_core::patch_catalog_cache::cc1::Observation;

use super::measurement_store::{
    self, Appender, Cc1, DrumKit, DrumKitAssignment, Key, Kind, Load, LoadTimes, MeasurementKind,
    Sfz, SfzWeight,
};
use super::report_progress;

/// 計測を 1 行ずつ受け取る。受け取った行は計測データへ追記される。
pub(super) type Sink<'s, V> = dyn FnMut(Key, V) + 's;

/// 計測データにも `portable/` にも無い行だけを渡して測らせる。
pub(super) trait Measure {
    fn load(&mut self, keys: &[Key], sink: &mut Sink<'_, LoadTimes>) -> Result<()>;
    fn sfz(&mut self, keys: &[Key], sink: &mut Sink<'_, Option<SfzWeight>>) -> Result<()>;
    fn drum_kit(&mut self, keys: &[Key], sink: &mut Sink<'_, DrumKitAssignment>) -> Result<()>;
    /// 鍵の `plugin_version` は、今この PC にある plugin の version。
    fn cc1(&mut self, keys: &[Key], sink: &mut Sink<'_, Observation>) -> Result<()>;
}

/// 種類ごとに、値が要る行の鍵。対象外の行（`.sfz` 以外の sfz 集計など）は含めない。
#[derive(Default)]
pub(super) struct Wanted {
    pub load: Vec<Key>,
    pub sfz: Vec<Key>,
    pub drum_kit: Vec<Key>,
    pub cc1: Vec<Key>,
}

/// `portable/` から読んだ値。
#[derive(Default)]
pub(super) struct Portable {
    pub load: BTreeMap<Key, LoadTimes>,
    pub sfz: BTreeMap<Key, Option<SfzWeight>>,
    pub drum_kit: BTreeMap<Key, DrumKitAssignment>,
    pub cc1: BTreeMap<Key, Observation>,
}

/// `Wanted` の全行の値。
pub(super) struct Measured {
    pub load: Filled<LoadTimes>,
    pub sfz: Filled<Option<SfzWeight>>,
    pub drum_kit: Filled<DrumKitAssignment>,
    pub cc1: Filled<Observation>,
}

pub(super) struct Filled<V> {
    pub values: BTreeMap<Key, V>,
    pub from_store: usize,
    pub imported: usize,
    pub measured: usize,
}

pub(super) fn run(
    dir: &Path,
    portable: Portable,
    wanted: &Wanted,
    remeasure: &[MeasurementKind],
    measure: &mut impl Measure,
) -> Result<Measured> {
    Ok(Measured {
        load: fill::<Load>(dir, portable.load, &wanted.load, remeasure, |keys, sink| {
            measure.load(keys, sink)
        })?,
        sfz: fill::<Sfz>(dir, portable.sfz, &wanted.sfz, remeasure, |keys, sink| {
            measure.sfz(keys, sink)
        })?,
        drum_kit: fill::<DrumKit>(
            dir,
            portable.drum_kit,
            &wanted.drum_kit,
            remeasure,
            |keys, sink| measure.drum_kit(keys, sink),
        )?,
        cc1: fill::<Cc1>(dir, portable.cc1, &wanted.cc1, remeasure, |keys, sink| {
            measure.cc1(keys, sink)
        })?,
    })
}

fn fill<K: Kind>(
    dir: &Path,
    portable: BTreeMap<Key, K::Value>,
    wanted: &[Key],
    remeasure: &[MeasurementKind],
    measure: impl FnOnce(&[Key], &mut Sink<'_, K::Value>) -> Result<()>,
) -> Result<Filled<K::Value>> {
    let remeasuring = remeasure.contains(&K::KIND);
    if remeasuring {
        measurement_store::remove::<K>(dir)?;
    }
    let mut stored = measurement_store::read::<K>(dir);
    stored.retain(|_, value| K::reusable(value));
    let mut appender = Appender::<K>::open(dir)?;
    let append = |appender: &mut Appender<K>, key: &Key, value: &K::Value| {
        // 書けなくても今回の構築には値があるので止めない。次回はその行を測り直すだけ。
        if let Err(error) = appender.append(key, value) {
            eprintln!("{error:#}");
        }
    };
    let mut imported_keys = BTreeSet::new();
    if !remeasuring {
        for (key, value) in portable {
            if K::reusable(&value) && !stored.contains_key(&key) {
                append(&mut appender, &key, &value);
                imported_keys.insert(key.clone());
                stored.insert(key, value);
            }
        }
    }
    let mut filled = Filled {
        values: BTreeMap::new(),
        from_store: 0,
        imported: 0,
        measured: 0,
    };
    let mut missing = Vec::new();
    for key in wanted {
        match stored.remove(key) {
            Some(value) => {
                if imported_keys.contains(key) {
                    filled.imported += 1;
                } else {
                    filled.from_store += 1;
                }
                filled.values.insert(key.clone(), value);
            }
            None => missing.push(key.clone()),
        }
    }
    if !missing.is_empty() {
        measure(&missing, &mut |key, value| {
            append(&mut appender, &key, &value);
            filled.measured += 1;
            filled.values.insert(key, value);
        })?;
    }
    report_progress(format!(
        "計測データ {}: 保存済み {}件 / portable/ から取り込み {}件 / 計測 {}件{}",
        K::FILE_NAME,
        filled.from_store,
        filled.imported,
        filled.measured,
        if remeasuring {
            "（--remeasure で全行を測り直し）"
        } else {
            ""
        }
    ));
    Ok(filled)
}

#[cfg(test)]
mod tests;
