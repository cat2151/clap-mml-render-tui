//! この PC の plugin と音色 file を使って実際に測る。

use std::collections::{BTreeMap, HashMap};

use anyhow::{Context, Result};
use cmrt_core::PatchRef;
use cmrt_runtime::{CatalogPlugin, Config};
use cmrt_tui_core::patch_catalog_cache::cc1::Observation;
use cmrt_tui_core::patch_load::PatchLoadMeasurement;

use super::measurement_reuse::{Measure, Sink};
use super::measurement_store::{DrumKitAssignment, Key, LoadTimes, SfzWeight};
use super::{cc1, drum_kits, progress, sfz_weights};

pub(super) struct LocalMeasurer<'a> {
    pub cfg: &'a Config,
    pub plugins: &'a [CatalogPlugin],
    /// display → 検索用の小文字の値。load 計測の入力の形に合わせる。
    pub search_values: HashMap<&'a str, &'a str>,
    pub refs: HashMap<&'a str, &'a PatchRef>,
    pub libraries: &'a cc1::Libraries<'a>,
    /// drum kit の割当 note を抽出できなかった行。catalog の注記に出す。
    pub drum_kit_failures: Vec<String>,
}

impl LocalMeasurer<'_> {
    /// 各 key の display で空の計測を作り、`record` に埋めさせてから 1 行ずつ渡す。
    fn record_by_display<V>(
        &self,
        keys: &[Key],
        record: impl FnOnce(&mut BTreeMap<String, PatchLoadMeasurement>),
        value: impl Fn(&PatchLoadMeasurement) -> V,
        sink: &mut Sink<'_, V>,
    ) {
        let mut measurements: BTreeMap<String, PatchLoadMeasurement> = keys
            .iter()
            .map(|key| (key.display.clone(), PatchLoadMeasurement::default()))
            .collect();
        record(&mut measurements);
        for key in keys {
            sink(key.clone(), value(&measurements[&key.display]));
        }
    }
}

impl Measure for LocalMeasurer<'_> {
    fn load(&mut self, keys: &[Key], sink: &mut Sink<'_, LoadTimes>) -> Result<()> {
        let pairs = keys
            .iter()
            .map(|key| {
                let search = self
                    .search_values
                    .get(key.display.as_str())
                    .with_context(|| format!("音色一覧に無い音色です: {}", key.display))?;
                Ok((key.display.clone(), search.to_string()))
            })
            .collect::<Result<Vec<_>>>()?;
        let keys: HashMap<&str, &Key> =
            keys.iter().map(|key| (key.display.as_str(), key)).collect();
        progress::run("未計測音色の load 時間を計測", || {
            super::collect_patch_load_measurements(self.cfg, &pairs, &mut |display, measurement| {
                sink(
                    keys[display].clone(),
                    LoadTimes::from_measurement(measurement),
                );
            })
        })
    }

    fn sfz(&mut self, keys: &[Key], sink: &mut Sink<'_, Option<SfzWeight>>) -> Result<()> {
        progress::run(
            "SFZ が参照する sample の数と容量を集計",
            || {
                self.record_by_display(
                    keys,
                    |measurements| {
                        sfz_weights::record(self.plugins, measurements);
                    },
                    SfzWeight::from_measurement,
                    sink,
                );
                Ok(())
            },
        )
    }

    fn drum_kit(&mut self, keys: &[Key], sink: &mut Sink<'_, DrumKitAssignment>) -> Result<()> {
        let mut failures = Vec::new();
        progress::run(
            "Drum kit を判定し、割当 note 一覧を抽出",
            || {
                self.record_by_display(
                    keys,
                    |measurements| failures = drum_kits::record(self.plugins, measurements),
                    DrumKitAssignment::from_measurement,
                    sink,
                );
                Ok(())
            },
        )?;
        self.drum_kit_failures.extend(failures);
        Ok(())
    }

    fn cc1(&mut self, keys: &[Key], sink: &mut Sink<'_, Observation>) -> Result<()> {
        let patches = keys
            .iter()
            .map(|key| {
                let patch = self
                    .refs
                    .get(key.display.as_str())
                    .with_context(|| format!("音色一覧に無い音色です: {}", key.display))?;
                Ok((key.clone(), *patch))
            })
            .collect::<Result<Vec<_>>>()?;
        progress::run("CC1 の判定が無い音色を調査", || {
            self.libraries.measure(&patches, sink)
        })
    }
}
