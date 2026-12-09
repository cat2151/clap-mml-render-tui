use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::Path;

use anyhow::{Context, Result};
use zip::ZipArchive;

const PACK_DIR: &str = "TR-909-96kHz-24bit";
const README_NAME: &str = "Readme.txt";

pub(super) fn extract_pack(
    zip_path: &Path,
    output: &Path,
    samples: &BTreeSet<&Path>,
    bundle: &Path,
) -> Result<()> {
    let context = || format!("ZIP を開けません: {}", zip_path.display());
    let file = File::open(zip_path).with_context(context)?;
    let mut archive = ZipArchive::new(BufReader::new(file)).with_context(context)?;
    for sample in samples {
        // ZIP の項目名は検索にのみ使い、出力パスはキットのサンプル定義から作る。
        let name = sample
            .to_str()
            .context("サンプルのパスを UTF-8 で表せません")?
            .replace(std::path::MAIN_SEPARATOR, "/");
        let entry = format!("{PACK_DIR}/{name}");
        let mut wav = archive.by_name(&entry).with_context(|| {
            format!(
                "ZIP 内の WAV を開けません: {} / {entry}",
                zip_path.display()
            )
        })?;
        let path = output.join(sample);
        fs::create_dir_all(path.parent().context("WAV の展開先が不明です")?)?;
        io::copy(&mut wav, &mut File::create(&path)?)
            .with_context(|| format!("WAV を展開できません: {entry}"))?;
    }
    let entry = format!("{PACK_DIR}/{README_NAME}");
    let mut readme = archive.by_name(&entry).with_context(|| {
        format!(
            "ZIP 内の README を開けません: {} / {entry}",
            zip_path.display()
        )
    })?;
    let path = bundle.join(README_NAME);
    fs::create_dir_all(bundle)?;
    io::copy(&mut readme, &mut File::create(&path)?)
        .with_context(|| format!("README を展開できません: {}", path.display()))?;
    Ok(())
}
