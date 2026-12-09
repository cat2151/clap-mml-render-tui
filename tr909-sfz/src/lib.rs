//! TR-909 Ultimate Sample Pack の ZIP から演奏用の SFZ と FLAC を生成する。

mod archive;
mod flac;
mod kit;
mod knobs;
mod readme;
mod sfz;

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

pub const ARCHIVE_NAME: &str = "TR-909-96kHz-24bit.zip";
const KIT_NAME: &str = "TR-909 Ultimate";
const SFZ_NAME: &str = "TR-909 Ultimate.sfz";

/// 生成した SFZ のパス、演奏鍵数、参照するサンプルファイルの数。
pub struct Summary {
    pub sfz_path: PathBuf,
    pub voices: usize,
    pub samples: usize,
}

/// SFZ 置き場の ZIP を展開し、キット全体を同じ置き場に公開する。
pub fn generate(sfz_root: &Path) -> Result<Summary> {
    let destination = sfz_root.join(KIT_NAME);
    match destination.symlink_metadata() {
        Ok(_) => bail!("出力先が既にあります: {}", destination.display()),
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => {
            return Err(error)
                .with_context(|| format!("出力先を確認できません: {}", destination.display()))
        }
    }

    let groups = kit::groups();
    let samples: BTreeSet<_> = groups
        .iter()
        .flat_map(|group| group.layers.iter().map(|layer| layer.sample.as_path()))
        .collect();
    let staging = tempfile::tempdir_in(sfz_root)
        .with_context(|| format!("作業用ディレクトリを作成できません: {}", sfz_root.display()))?;
    let input = staging.path().join("wav");
    let bundle = staging.path().join(KIT_NAME);
    archive::extract_pack(&sfz_root.join(ARCHIVE_NAME), &input, &samples, &bundle)?;
    flac::convert(&input, &bundle.join(flac::SAMPLES_DIR), &samples)?;
    fs::write(bundle.join(SFZ_NAME), sfz::render(&groups)?).with_context(|| {
        format!(
            "SFZ を書き込めません: {}",
            destination.join(SFZ_NAME).display()
        )
    })?;
    readme::write(&bundle)?;
    fs::rename(&bundle, &destination)
        .with_context(|| format!("キットを配置できません: {}", destination.display()))?;

    Ok(Summary {
        sfz_path: destination.join(SFZ_NAME),
        voices: kit::note_labels().count(),
        samples: samples.len(),
    })
}

#[cfg(test)]
mod tests;
