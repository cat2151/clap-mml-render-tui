//! Assess CC1-dependent pitch for the catalog rows that have no stored result.

use std::{collections::BTreeMap, path::Path};

use anyhow::{Context, Result};
use cmrt_core::{load_entry, select_descriptor, AudioPluginInfo, PatchRef, PluginEntry, PluginKey};
use cmrt_tui_core::patch_catalog_cache::cc1::{Cache, Observation, FILE_NAME};
use cmrt_tui_core::patch_plugins::PatchPlugins;

use super::measurement_store::Key;
use super::{cache_writer, report_progress};

mod audio;
mod pitch;
mod routing;
mod worker;

pub use worker::{run_cc1_worker, CC1_WORKER_COMMAND};

#[cfg(test)]
mod tests;

pub(super) fn write(catalog_path: &Path, cache: &Cache) -> Result<()> {
    let path = catalog_path.with_file_name(FILE_NAME);
    cache_writer::write_bytes(&path, &serde_json::to_vec_pretty(cache)?)
}

/// catalog に行がある plugin を 1 回ずつ開いたもの。version で保存済みの判定を引き当てる。
pub(super) struct Libraries<'a> {
    by_plugin: BTreeMap<PluginKey, Result<Library<'a>, String>>,
}

impl<'a> Libraries<'a> {
    pub(super) fn open<'p>(
        plugins: &'a PatchPlugins,
        patches: impl IntoIterator<Item = &'p PatchRef>,
    ) -> Self {
        let mut by_plugin = BTreeMap::new();
        for patch in patches {
            if by_plugin.contains_key(&patch.plugin) {
                continue;
            }
            let library = plugins
                .audio_info_for_ref(patch)
                .map_err(Into::into)
                .and_then(Library::open)
                .map_err(|error| format!("{error:#}"));
            match &library {
                Ok(library) => report_progress(format!(
                    "CC1 {}: version {}",
                    library.info.name, library.version
                )),
                Err(error) => report_progress(format!(
                    "CC1 {}: CLAPを準備できません: {error}",
                    patch.plugin
                )),
            }
            by_plugin.insert(patch.plugin.clone(), library);
        }
        Self { by_plugin }
    }

    /// 開けなかった plugin は `None`。その行は保存も計測もできない。
    pub(super) fn version(&self, plugin: &PluginKey) -> Option<&str> {
        match self.by_plugin.get(plugin)? {
            Ok(library) => Some(&library.version),
            Err(_) => None,
        }
    }

    /// CLAP を開けなかった plugin の行に入れる判定。
    pub(super) fn unavailable(&self, plugin: &PluginKey) -> Observation {
        let error = match self.by_plugin.get(plugin) {
            Some(Err(error)) => error.clone(),
            _ => "catalog に無い plugin です".to_string(),
        };
        Observation::MeasurementFailed {
            routing_unresolved: "CLAP descriptor を取得できず接続を確認できません".into(),
            plugin_version: None,
            error: format!("音声比較用の CLAP を開けません: {error}"),
        }
    }

    /// plugin ごとにまとめて調べ、1 行ずつ `sink` へ渡す。開けなかった plugin の行は渡されない前提。
    pub(super) fn measure(
        &self,
        patches: &[(Key, &PatchRef)],
        sink: &mut dyn FnMut(Key, Observation),
    ) -> Result<()> {
        let mut groups: BTreeMap<&PluginKey, Vec<&(Key, &PatchRef)>> = BTreeMap::new();
        for entry in patches {
            groups.entry(&entry.1.plugin).or_default().push(entry);
        }
        let total = patches.len();
        let mut index = 0;
        for (plugin, group) in groups {
            let library = match self.by_plugin.get(plugin) {
                Some(Ok(library)) => library,
                _ => anyhow::bail!("CC1: 開けていない plugin の行を調べようとしました: {plugin}"),
            };
            report_progress(format!(
                "CC1 {} {}: {}件の調査を開始します",
                library.info.name,
                library.version,
                group.len()
            ));
            let mut inspector = routing::Inspector::new(
                &library.id,
                &library.version,
                library.info,
                &library.entry,
            );
            let mut audio = worker::Client::new(library.info, &library.id, &library.version);
            for (key, patch) in group {
                index += 1;
                let label = || format!("CC1 [{index}/{total}] {}", patch.display);
                sink(
                    key.clone(),
                    library.observe(&mut inspector, &mut audio, patch, label),
                );
                if index % 1000 == 0 || index == total {
                    report_progress(format!("CC1 {index}/{total}件を調査しました"));
                }
            }
        }
        Ok(())
    }
}

struct Library<'a> {
    info: &'a AudioPluginInfo,
    entry: PluginEntry,
    id: String,
    version: String,
}

impl<'a> Library<'a> {
    fn open(info: &'a AudioPluginInfo) -> Result<Self> {
        let entry = load_entry(&info.plugin_path)?;
        let descriptor = select_descriptor(&entry, info.plugin_id.as_deref())?;
        let version = cmrt_tui_core::patch_catalog_cache::cc1::version::assessed_version(
            &descriptor.id,
            &descriptor.version,
            &info.plugin_path,
        );
        Ok(Self {
            info,
            entry,
            id: descriptor.id,
            version,
        })
    }

    fn observe(
        &self,
        inspector: &mut routing::Inspector,
        audio: &mut worker::Client,
        patch: &PatchRef,
        label: impl FnOnce() -> String,
    ) -> Observation {
        let wire = patch.wire();
        let parsed = cmrt_core::parse_patch_wire(&wire).context("音色のwireを解釈できません");
        let (wire, path) = match parsed {
            Ok(wire) => (wire, self.info.patch_base.resolve(wire.path)),
            Err(error) => return self.failed("接続確認用の音色を特定できません".into(), error),
        };
        let reason = match inspector.observe(&path) {
            Ok(observation) => return observation,
            Err(error) => format!("{error:#}"),
        };
        let label = label();
        report_progress(format!("{label}: CC1=0/127 を描画・解析します"));
        let started = std::time::Instant::now();
        match audio.observe(wire.with_path(&path), reason.clone()) {
            Ok(observation) => {
                report_progress(format!(
                    "{label}: 音声比較完了 ({:.2}秒)",
                    started.elapsed().as_secs_f64()
                ));
                observation
            }
            Err(error) => {
                report_progress(format!("{label}: 音声比較に失敗: {error:#}"));
                self.failed(reason, error)
            }
        }
    }

    fn failed(&self, routing_unresolved: String, error: anyhow::Error) -> Observation {
        Observation::MeasurementFailed {
            routing_unresolved,
            plugin_version: Some(self.version.clone()),
            error: format!("{error:#}"),
        }
    }
}
