//! 統合 catalog と同じ行から、plugin ごとに「同梱」と「手動導入」を分けた file を書く。
//!
//! 置き場は `patch-catalog/portable/`。別の PC へはこの dir だけを持って行く:
//! - `instrument/<plugin 名>/{bundled,manually-installed}.json` と `effect/<plugin 名>/{bundled,manually-installed}.json`
//! - `sfz/<library 名>.json`（Sforzando。sfz library ごとに公式が違うので同梱/手動導入に分けない）
//!
//! 行が 1 件以上ある plugin では `manually-installed.json` を 0 件でも書き、「無い」と「数えていない」を
//! file の有無で区別する。同梱かどうかは server の `preset_origin` が決め、ここは plugin 名で分岐しない。
//! 別の PC へ持って行っても使えるよう、plugin と音色置き場のパスを書かない。plugin は `plugin_id` で指し、
//! 行の文中（load error・CC1 判定）にある音色置き場のパスは `display` と同じ基点からの相対に直す。
//! load 時間は別の PC でも目安になるので書く。
//! instrument と sfz の 1 行は `catalog.json` の 1 行に、その行の CC1 判定を足した形。
//! 書くたびに `portable/` を丸ごと作り直し、catalog から消えた plugin の file を残さない。

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use cmrt_core::{AudioEffectCatalog, AudioEffectPluginInfo, PluginKey};
use cmrt_runtime::{preset_origin, PatchBase, PresetOrigin};
use cmrt_tui_core::patch_catalog_cache::cc1::{Cache as Cc1Cache, Record};
use serde::Serialize;
use serde_json::Value;

use super::{CacheFile, CachedPatch, CachedPlugin};

mod reader;

pub(super) use reader::read as read_measurements;

pub(super) const DIR_NAME: &str = "portable";
const FORMAT_VERSION: u32 = 2;
const INSTRUMENT_DIR: &str = "instrument";
const EFFECT_DIR: &str = "effect";
const SFZ_DIR: &str = "sfz";
const BUNDLED: &str = "bundled";
const MANUALLY_INSTALLED: &str = "manually-installed";
const SFZ_LIBRARY: &str = "sfz-library";

pub(super) fn dir() -> Option<PathBuf> {
    crate::config::config_app_dir().map(|dir| dir.join("patch-catalog").join(DIR_NAME))
}

pub(super) fn write(
    dir: &Path,
    catalog: &CacheFile,
    cc1: &Cc1Cache,
    effects: &AudioEffectCatalog,
) -> Result<()> {
    let mut files = instrument_files(catalog, cc1)?;
    files.extend(effect_files(effects)?);
    replace_dir(dir, &files)
}

#[derive(Serialize)]
struct PatchFile<'a> {
    format_version: u32,
    plugin: PluginHeader<'a>,
    origin: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    library: Option<String>,
    patches: Vec<PatchRow>,
    /// 別の plugin が同じ file 名になったことを見分けるためだけに持つ。
    #[serde(skip)]
    owner: &'a CachedPlugin,
}

#[derive(Serialize)]
struct PluginHeader<'a> {
    name: &'a str,
    plugin_id: &'a str,
}

/// `CachedPatch` と同じ field 名なので、`CachedPatch` として deserialize できる。
#[derive(Serialize)]
struct PatchRow {
    #[serde(flatten)]
    patch: Value,
    cc1: Option<Cc1Assessment>,
}

impl PatchRow {
    fn new(
        patch: &CachedPatch,
        cc1: Option<Cc1Assessment>,
        base_rewrites: &[(String, String)],
    ) -> Result<Self> {
        let mut patch = serde_json::to_value(patch)?;
        relativize_strings(&mut patch, base_rewrites);
        Ok(Self { patch, cc1 })
    }
}

#[derive(Serialize)]
struct Cc1Assessment {
    pitch_change_likely: bool,
    observation: Value,
}

impl Cc1Assessment {
    fn new(record: &Record, base_rewrites: &[(String, String)]) -> Result<Self> {
        let mut observation = serde_json::to_value(&record.observation)?;
        relativize_strings(&mut observation, base_rewrites);
        Ok(Self {
            pitch_change_likely: record.pitch_change_likely,
            observation,
        })
    }
}

#[derive(Serialize)]
struct EffectFile<'a> {
    format_version: u32,
    plugin: PluginHeader<'a>,
    origin: &'static str,
    presets: Vec<EffectRow<'a>>,
}

#[derive(Serialize)]
struct EffectRow<'a> {
    json_key: &'a str,
    value: &'a str,
    display: &'a str,
}

fn instrument_files(catalog: &CacheFile, cc1: &Cc1Cache) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let plugins: HashMap<PluginKey, &CachedPlugin> = catalog
        .plugins
        .iter()
        .map(|plugin| {
            let key = PluginKey::from_identity(plugin.plugin_id.as_deref(), &plugin.plugin_path);
            (key, plugin)
        })
        .collect();
    let records: HashMap<(&str, &str), &Record> = cc1
        .records
        .iter()
        .map(|record| {
            let key = (record.patch.plugin.as_str(), record.patch.display.as_str());
            (key, record)
        })
        .collect();
    let mut files: BTreeMap<PathBuf, PatchFile> = BTreeMap::new();
    for patch in &catalog.patches {
        let reference = &patch.audio.reference;
        let plugin = *plugins.get(&reference.plugin).with_context(|| {
            format!(
                "catalog の plugin 一覧に無い plugin の行があります: {}",
                reference.plugin
            )
        })?;
        // plugin_id の無い plugin は path でしか指せず、別の PC で同じ plugin を見つけられない。
        let Some(plugin_id) = plugin.plugin_id.as_deref() else {
            bail!(
                "plugin_id の無い plugin は機種に依存しない file に書けません: {}",
                plugin.name
            );
        };
        if Path::new(&reference.display).is_absolute() {
            bail!(
                "置き場からの相対でない音色は機種に依存しない file に書けません: {} {}",
                plugin.name,
                reference.display
            );
        }
        let (relative, origin, library) = match preset_origin(plugin_id, &reference.display) {
            PresetOrigin::SfzLibrary(library) => (
                Path::new(SFZ_DIR).join(format!("{}.json", file_component(&library))),
                SFZ_LIBRARY,
                Some(library),
            ),
            origin => {
                let dir = Path::new(INSTRUMENT_DIR).join(file_component(&plugin.name));
                for name in [BUNDLED, MANUALLY_INSTALLED] {
                    patch_file(
                        &mut files,
                        dir.join(format!("{name}.json")),
                        plugin,
                        name,
                        None,
                    )?;
                }
                let name = if origin == PresetOrigin::Bundled {
                    BUNDLED
                } else {
                    MANUALLY_INSTALLED
                };
                (dir.join(format!("{name}.json")), name, None)
            }
        };
        let rewrites = base_rewrites(&plugin.base);
        let cc1 = records
            .get(&(reference.plugin.as_str(), reference.display.as_str()))
            .map(|record| Cc1Assessment::new(record, &rewrites))
            .transpose()?;
        let row = PatchRow::new(patch, cc1, &rewrites)?;
        patch_file(&mut files, relative, plugin, origin, library)?
            .patches
            .push(row);
    }
    files
        .into_iter()
        .map(|(relative, file)| Ok((relative, serde_json::to_vec_pretty(&file)?)))
        .collect()
}

/// 別の plugin が同じ file 名になったら、混ぜずに失敗させる。
fn patch_file<'f, 'a>(
    files: &'f mut BTreeMap<PathBuf, PatchFile<'a>>,
    relative: PathBuf,
    plugin: &'a CachedPlugin,
    origin: &'static str,
    library: Option<String>,
) -> Result<&'f mut PatchFile<'a>> {
    let file = files.entry(relative.clone()).or_insert_with(|| PatchFile {
        format_version: FORMAT_VERSION,
        plugin: PluginHeader {
            name: &plugin.name,
            plugin_id: plugin.plugin_id.as_deref().unwrap_or_default(),
        },
        origin,
        library,
        patches: Vec::new(),
        owner: plugin,
    });
    if !std::ptr::eq(file.owner, plugin) {
        bail!(
            "plugin {} と {} が同じ file になります: {}",
            file.owner.name,
            plugin.name,
            relative.display()
        );
    }
    Ok(file)
}

fn effect_files(effects: &AudioEffectCatalog) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let plugins: HashMap<&PluginKey, &AudioEffectPluginInfo> = effects
        .plugins()
        .iter()
        .map(|plugin| (&plugin.key, plugin))
        .collect();
    let mut files: BTreeMap<PathBuf, (&AudioEffectPluginInfo, EffectFile)> = BTreeMap::new();
    for preset in effects.presets() {
        let plugin = *plugins.get(&preset.plugin).with_context(|| {
            format!(
                "effect catalog の plugin 一覧に無い preset があります: {}",
                preset.display
            )
        })?;
        let dir = Path::new(EFFECT_DIR).join(file_component(&plugin.name));
        for name in [BUNDLED, MANUALLY_INSTALLED] {
            let relative = dir.join(format!("{name}.json"));
            let (owner, _) = files.entry(relative.clone()).or_insert_with(|| {
                let file = EffectFile {
                    format_version: FORMAT_VERSION,
                    plugin: PluginHeader {
                        name: &plugin.name,
                        plugin_id: &plugin.plugin_id,
                    },
                    origin: name,
                    presets: Vec::new(),
                };
                (plugin, file)
            });
            if !std::ptr::eq(*owner, plugin) {
                bail!(
                    "effect plugin {} と {} が同じ file になります: {}",
                    owner.name,
                    plugin.name,
                    relative.display()
                );
            }
        }
        let display = preset
            .path
            .strip_prefix(&plugin.preset_root)
            .unwrap_or(&preset.path)
            .to_string_lossy();
        let name = match preset_origin(&plugin.plugin_id, &display) {
            PresetOrigin::Bundled => BUNDLED,
            _ => MANUALLY_INSTALLED,
        };
        let (_, file) = files
            .get_mut(&dir.join(format!("{name}.json")))
            .context("effect の file を用意できません")?;
        file.presets.push(EffectRow {
            json_key: &preset.json_key,
            value: &preset.value,
            display: &preset.display,
        });
    }
    files
        .into_iter()
        .map(|(relative, (_, file))| Ok((relative, serde_json::to_vec_pretty(&file)?)))
        .collect()
}

/// 音色置き場の絶対パスを `display` と同じ表記へ直すための (置き換え前, 置き換え後) の組。
/// 区切り文字の向き違いも含め、末尾に区切りを付けて長い順に並べる。
fn base_rewrites(base: &PatchBase) -> Vec<(String, String)> {
    // (基点の dir, display での表記)。PerRoot の display は置き場のラベルから始まる。
    let roots: Vec<(&str, &str)> = match base {
        PatchBase::None => Vec::new(),
        PatchBase::Shared(root) => vec![(root.as_str(), "")],
        PatchBase::PerRoot(roots) => roots
            .iter()
            .map(|root| (root.dir.as_str(), root.label.as_str()))
            .collect(),
    };
    let mut rewrites: Vec<(String, String)> = roots
        .into_iter()
        .map(|(dir, label)| (dir.trim_end_matches(['/', '\\']), label))
        .filter(|(dir, _)| !dir.is_empty())
        .flat_map(|(dir, label)| {
            ['\\', '/'].map(|separator| {
                let other = if separator == '/' { '\\' } else { '/' };
                let replacement = if label.is_empty() {
                    String::new()
                } else {
                    format!("{label}{separator}")
                };
                (
                    format!("{}{separator}", dir.replace(other, &separator.to_string())),
                    replacement,
                )
            })
        })
        .collect();
    rewrites.sort_by_key(|(prefix, _)| std::cmp::Reverse(prefix.len()));
    rewrites.dedup();
    rewrites
}

/// JSON 中の全文字列で、音色置き場の絶対パスを `display` と同じ相対表記にする。
fn relativize_strings(value: &mut Value, rewrites: &[(String, String)]) {
    match value {
        Value::String(text) => {
            for (prefix, replacement) in rewrites {
                if text.contains(prefix.as_str()) {
                    *text = text.replace(prefix.as_str(), replacement);
                }
            }
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| relativize_strings(item, rewrites)),
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|field| relativize_strings(field, rewrites)),
        _ => {}
    }
}

/// plugin 名・library 名を、Windows でも 1 段の file 名として使える形にする。
fn file_component(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = replaced.trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        "_".to_string()
    } else {
        trimmed.to_string()
    }
}

/// 隣の一時 dir に全部書いてから入れ替え、途中で失敗しても前回の dir を壊さない。
fn replace_dir(dir: &Path, files: &[(PathBuf, Vec<u8>)]) -> Result<()> {
    let staging = dir.with_file_name(format!("{DIR_NAME}.{}.tmp", std::process::id()));
    let retired = dir.with_file_name(format!("{DIR_NAME}.{}.old", std::process::id()));
    remove_dir_if_exists(&staging)?;
    for (relative, bytes) in files {
        let path = staging.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("dir を作れません: {}", parent.display()))?;
        }
        fs::write(&path, bytes).with_context(|| format!("書けません: {}", path.display()))?;
    }
    if files.is_empty() {
        fs::create_dir_all(&staging)
            .with_context(|| format!("dir を作れません: {}", staging.display()))?;
    }
    remove_dir_if_exists(&retired)?;
    let had_previous = dir.exists();
    if had_previous {
        fs::rename(dir, &retired)
            .with_context(|| format!("前回の dir を退避できません: {}", dir.display()))?;
    }
    if let Err(error) = fs::rename(&staging, dir) {
        if had_previous {
            let _ = fs::rename(&retired, dir);
        }
        return Err(error).with_context(|| format!("dir を置換できません: {}", dir.display()));
    }
    // 残っても次回の構築で消すだけなので、消せなくても失敗にしない。
    let _ = fs::remove_dir_all(&retired);
    Ok(())
}

fn remove_dir_if_exists(dir: &Path) -> Result<()> {
    match fs::remove_dir_all(dir) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(error).with_context(|| format!("dir を消せません: {}", dir.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
