//! 時間のかかる計測の結果を、計測の種類ごとに 1 file の JSONL として持つ。
//!
//! 1 行は `{"plugin_id", "display", ["plugin_version"], "value"}`。追記だけで書き換えない。
//! 同じ鍵の行が複数あれば後の行を採る。読めない行（kill 直後の書きかけの最終行など）は捨てる。

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead as _, BufReader, Write as _};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use cmrt_tui_core::patch_catalog_cache::cc1::Observation;
use cmrt_tui_core::patch_load::PatchLoadMeasurement;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// 構築は `cache/`・`portable/` を書き直すが、この dir には追記だけする。
pub(super) fn dir() -> Option<PathBuf> {
    crate::config::config_app_dir().map(|dir| dir.join("patch-catalog").join("measurements"))
}

/// `cmrt build-patch-catalog-cache --remeasure` で選ぶ計測の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum MeasurementKind {
    /// 音色の load 時間
    Load,
    /// `.sfz` が参照する sample の数と容量
    Sfz,
    /// drum kit の判定と割当 note
    DrumKit,
    /// CC1 で音程が変わるかの判定
    Cc1,
}

/// 計測の種類。file 名・鍵に plugin の version を含むか・値の型を決める。
pub(super) trait Kind {
    const KIND: MeasurementKind;
    const FILE_NAME: &'static str;
    /// plugin が更新されると結果が変わり得る計測は、version 違いを別の行として扱う。
    const KEYED_BY_PLUGIN_VERSION: bool;
    type Value: Serialize + DeserializeOwned;

    /// `false` の値は持っていても使わず、測り直す。
    fn reusable(_value: &Self::Value) -> bool {
        true
    }
}

pub(super) struct Load;
pub(super) struct Sfz;
pub(super) struct DrumKit;
pub(super) struct Cc1;

impl Kind for Load {
    const KIND: MeasurementKind = MeasurementKind::Load;
    const FILE_NAME: &'static str = "load.jsonl";
    const KEYED_BY_PLUGIN_VERSION: bool = false;
    type Value = LoadTimes;

    /// error で終わった load は一時的な失敗のことがあるので、毎回測り直す。
    fn reusable(value: &LoadTimes) -> bool {
        value.second_load_ms.is_some()
    }
}

impl Kind for Sfz {
    const KIND: MeasurementKind = MeasurementKind::Sfz;
    const FILE_NAME: &'static str = "sfz.jsonl";
    const KEYED_BY_PLUGIN_VERSION: bool = false;
    /// `None` は集計失敗。
    type Value = Option<SfzWeight>;
}

impl Kind for DrumKit {
    const KIND: MeasurementKind = MeasurementKind::DrumKit;
    const FILE_NAME: &'static str = "drum-kit.jsonl";
    const KEYED_BY_PLUGIN_VERSION: bool = false;
    type Value = DrumKitAssignment;

    /// kit なのに割当 note を抽出できなかった行は、毎回抽出し直して失敗の理由を catalog に残す。
    fn reusable(value: &DrumKitAssignment) -> bool {
        !value.drum_kit || value.drum_kit_notes.is_some()
    }
}

impl Kind for Cc1 {
    const KIND: MeasurementKind = MeasurementKind::Cc1;
    const FILE_NAME: &'static str = "cc1.jsonl";
    const KEYED_BY_PLUGIN_VERSION: bool = true;
    type Value = Observation;
}

/// field 名と意味は `PatchLoadMeasurement` の同名 field と同じ。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct LoadTimes {
    pub second_load_ms: Option<u64>,
    pub first_load_error: Option<String>,
    pub second_load_error: Option<String>,
}

impl LoadTimes {
    pub(super) fn from_measurement(measurement: &PatchLoadMeasurement) -> Self {
        Self {
            second_load_ms: measurement.second_load_ms,
            first_load_error: measurement.first_load_error.clone(),
            second_load_error: measurement.second_load_error.clone(),
        }
    }

    pub(super) fn apply_to(self, measurement: &mut PatchLoadMeasurement) {
        measurement.second_load_ms = self.second_load_ms;
        measurement.first_load_error = self.first_load_error;
        measurement.second_load_error = self.second_load_error;
    }
}

/// 意味は `PatchLoadMeasurement` の `sfz_sample_files`・`sfz_sample_bytes`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct SfzWeight {
    pub files: u32,
    pub bytes: u64,
}

impl SfzWeight {
    /// 片方でも欠けていれば集計失敗（`None`）。
    pub(super) fn from_measurement(measurement: &PatchLoadMeasurement) -> Option<Self> {
        Some(Self {
            files: measurement.sfz_sample_files?,
            bytes: measurement.sfz_sample_bytes?,
        })
    }

    pub(super) fn apply_to(weight: Option<Self>, measurement: &mut PatchLoadMeasurement) {
        measurement.sfz_sample_files = weight.map(|weight| weight.files);
        measurement.sfz_sample_bytes = weight.map(|weight| weight.bytes);
    }
}

/// field 名と意味は `PatchLoadMeasurement` の同名 field と同じ。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct DrumKitAssignment {
    pub drum_kit: bool,
    #[serde(default)]
    pub drum_kit_notes: Option<Vec<u8>>,
    #[serde(default)]
    pub drum_kit_note_names: Vec<(u8, String)>,
    #[serde(default)]
    pub drum_kit_one_shot_notes: Vec<u8>,
}

impl DrumKitAssignment {
    pub(super) fn from_measurement(measurement: &PatchLoadMeasurement) -> Self {
        Self {
            drum_kit: measurement.drum_kit,
            drum_kit_notes: measurement.drum_kit_notes.clone(),
            drum_kit_note_names: measurement.drum_kit_note_names.clone(),
            drum_kit_one_shot_notes: measurement.drum_kit_one_shot_notes.clone(),
        }
    }

    pub(super) fn apply_to(self, measurement: &mut PatchLoadMeasurement) {
        measurement.drum_kit = self.drum_kit;
        measurement.drum_kit_notes = self.drum_kit_notes;
        measurement.drum_kit_note_names = self.drum_kit_note_names;
        measurement.drum_kit_one_shot_notes = self.drum_kit_one_shot_notes;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub(super) struct Key {
    pub plugin_id: String,
    pub display: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_version: Option<String>,
}

impl Key {
    pub(super) fn new(plugin_id: &str, display: &str) -> Self {
        Self {
            plugin_id: plugin_id.to_string(),
            display: display.to_string(),
            plugin_version: None,
        }
    }

    pub(super) fn with_plugin_version(plugin_id: &str, display: &str, version: &str) -> Self {
        Self {
            plugin_version: Some(version.to_string()),
            ..Self::new(plugin_id, display)
        }
    }

    fn fits<K: Kind>(&self) -> bool {
        self.plugin_version.is_some() == K::KEYED_BY_PLUGIN_VERSION
    }
}

#[derive(Serialize)]
struct LineOut<'a, V> {
    #[serde(flatten)]
    key: &'a Key,
    value: &'a V,
}

#[derive(Deserialize)]
struct LineIn<V> {
    #[serde(flatten)]
    key: Key,
    value: V,
}

pub(super) fn path<K: Kind>(dir: &Path) -> PathBuf {
    dir.join(K::FILE_NAME)
}

/// 測り直す種類の file を消す。無ければ何もしない。
pub(super) fn remove<K: Kind>(dir: &Path) -> Result<()> {
    let path = path::<K>(dir);
    match fs::remove_file(&path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(error).with_context(|| format!("計測データを消せません: {}", path.display()))
        }
        _ => Ok(()),
    }
}

/// file が無ければ空。種類に合わない鍵の行も捨てる。
pub(super) fn read<K: Kind>(dir: &Path) -> BTreeMap<Key, K::Value> {
    let Ok(file) = File::open(path::<K>(dir)) else {
        return BTreeMap::new();
    };
    BufReader::new(file)
        .lines()
        .map_while(std::io::Result::ok)
        .filter_map(|line| serde_json::from_str::<LineIn<K::Value>>(&line).ok())
        .filter(|line| line.key.fits::<K>())
        .map(|line| (line.key, line.value))
        .collect()
}

pub(super) struct Appender<K> {
    file: File,
    path: PathBuf,
    kind: PhantomData<K>,
}

impl<K: Kind> Appender<K> {
    pub(super) fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir)
            .with_context(|| format!("計測データの置き場を作れません: {}", dir.display()))?;
        let path = path::<K>(dir);
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .with_context(|| format!("計測データを開けません: {}", path.display()))?;
        Ok(Self {
            file,
            path,
            kind: PhantomData,
        })
    }

    /// 1 行を 1 回の write で書いて flush する。中断しても書き終えた行は残る。
    pub(super) fn append(&mut self, key: &Key, value: &K::Value) -> Result<()> {
        anyhow::ensure!(
            key.fits::<K>(),
            "{} の鍵に plugin の version を{}: {key:?}",
            K::FILE_NAME,
            if K::KEYED_BY_PLUGIN_VERSION {
                "含めてください"
            } else {
                "含めないでください"
            }
        );
        let mut line = serde_json::to_string(&LineOut { key, value })?;
        line.push('\n');
        self.file
            .write_all(line.as_bytes())
            .and_then(|()| self.file.flush())
            .with_context(|| format!("計測データへ書けません: {}", self.path.display()))
    }
}

#[cfg(test)]
mod tests;
