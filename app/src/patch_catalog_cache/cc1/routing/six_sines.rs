use std::path::Path;

use anyhow::{ensure, Context, Result};
use cmrt_core::{SixSinesPatch, SIX_SINES_VERIFIED_VERSION};
use cmrt_tui_core::patch_catalog_cache::cc1::RoutingClassification;

pub(super) fn ensure_verified(version: &str) -> Result<()> {
    ensure!(
        version == SIX_SINES_VERIFIED_VERSION,
        "Six Sines {version}: CC1 routing is verified only for {SIX_SINES_VERIFIED_VERSION}"
    );
    Ok(())
}

pub(super) fn observe(patch: &Path) -> Result<(RoutingClassification, String)> {
    let bytes = std::fs::read(patch).with_context(|| format!("cannot read {}", patch.display()))?;
    inspect(&bytes)
}

fn inspect(bytes: &[u8]) -> Result<(RoutingClassification, String)> {
    let patch = SixSinesPatch::parse(bytes)?;
    let destinations: Vec<_> = patch.cc1_destinations().into_iter().collect();
    let evidence = format!(
        "Six Sines .sxsnp: modulation source MIDI CC 1, active destinations (node:target ID) [{}], followed through macros, LFOs and envelopes. Scope: preset routing.",
        destinations.join(", ")
    );
    Ok((super::classification(patch.cc1()?), evidence))
}

#[cfg(test)]
mod tests;
