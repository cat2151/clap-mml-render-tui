use std::path::Path;

use anyhow::{bail, Result};
use cmrt_runtime::{catalog_plugin_roots, Config, SFORZANDO_PLUGIN_ID};
use cmrt_tr909_sfz::ARCHIVE_NAME;

pub(super) fn generate(cfg: &Config) -> Result<()> {
    let (plugins, _) = catalog_plugin_roots(cfg);
    let Some(sforzando) = plugins
        .into_iter()
        .find(|plugin| plugin.plugin_id.as_deref() == Some(SFORZANDO_PLUGIN_ID))
    else {
        bail!("カタログに Sforzando の SFZ 置き場がありません");
    };
    let mut roots = sforzando
        .dirs
        .iter()
        .map(Path::new)
        .filter(|root| root.join(ARCHIVE_NAME).is_file());
    let Some(root) = roots.next() else {
        bail!(
            "カタログの SFZ 置き場に {ARCHIVE_NAME} がありません: {}",
            sforzando.dirs.join(" / ")
        );
    };
    if let Some(other) = roots.next() {
        bail!(
            "{ARCHIVE_NAME} が複数の SFZ 置き場にあります: {} / {}",
            root.display(),
            other.display()
        );
    }
    let summary = cmrt_tr909_sfz::generate(root)?;
    println!(
        "TR-909 SFZ を生成しました（演奏鍵 {}、{} FLAC） {}",
        summary.voices,
        summary.samples,
        summary.sfz_path.display()
    );
    Ok(())
}
