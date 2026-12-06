//! catalog の音色分類を作る。

use anyhow::{Context, Result};
use cmrt_runtime::CatalogPlugin;

pub(super) fn describe_patches(
    plugins: &[CatalogPlugin],
    pairs: &[(String, String)],
) -> Result<Vec<cmrt_core::AudioPatch>> {
    let patch_plugins = cmrt_tui_core::patch_plugins::PatchPlugins::from_catalog(plugins.to_vec());
    pairs
        .iter()
        .map(|(display, _)| {
            let index = patch_plugins
                .index_for_patch(display)
                .map_err(anyhow::Error::new)?;
            let info = patch_plugins
                .audio_info(index)
                .with_context(|| format!("plugin情報がありません: {display}"))?;
            Ok(info.describe_patch(display, None))
        })
        .collect()
}
