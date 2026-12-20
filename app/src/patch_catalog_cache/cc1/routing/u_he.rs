use std::path::Path;

use anyhow::{ensure, Context, Result};
use cmrt_core::{H2pPatch, H2P_VERIFIED_VERSION};
use cmrt_tui_core::patch_catalog_cache::cc1::RoutingClassification;

/// `.h2p` に plugin の版は入っていないので、接続を確かめた版かどうかは plugin の版で決める。
pub(super) fn verified_product(id: &str, version: &str) -> Result<&'static str> {
    ensure!(
        version == H2P_VERIFIED_VERSION,
        "{id} {version}: CC1 routing is verified only for {H2P_VERIFIED_VERSION}"
    );
    cmrt_core::h2p_product_of(id).with_context(|| format!("{id} does not read .h2p"))
}

pub(super) fn observe(product: &str, patch: &Path) -> Result<(RoutingClassification, String)> {
    let bytes = std::fs::read(patch).with_context(|| format!("cannot read {}", patch.display()))?;
    inspect(product, &bytes)
}

fn inspect(product: &str, bytes: &[u8]) -> Result<(RoutingClassification, String)> {
    let patch = H2pPatch::parse(product, bytes)?;
    let destinations: Vec<_> = patch.cc1_destinations()?.into_iter().collect();
    let evidence = format!(
        "{product} .h2p: modulation source ModWhl, active destinations [{}], followed through the matrix, LFOs, envelopes and MSEG. Scope: preset routing.",
        destinations.join(", ")
    );
    Ok((super::classification(patch.cc1()?), evidence))
}

#[cfg(test)]
mod tests;
