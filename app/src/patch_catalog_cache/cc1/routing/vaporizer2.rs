use std::path::Path;

use anyhow::{ensure, Result};
use cmrt_core::{ensure_default_vaporizer2_mod_wheel, VvpPatch, VAPORIZER2_VERIFIED_VERSION};
use cmrt_tui_core::patch_catalog_cache::cc1::RoutingClassification;

/// CC1 の効き方はマシンごとの本体の設定でも変わるので、音色を読む前に 1 回だけ確かめる。
pub(super) fn ensure_verified(version: &str) -> Result<()> {
    ensure_verified_version(version)?;
    ensure_default_vaporizer2_mod_wheel()
}

fn ensure_verified_version(version: &str) -> Result<()> {
    ensure!(
        version == VAPORIZER2_VERIFIED_VERSION,
        "Vaporizer2 {version}: CC1 routing is verified only for {VAPORIZER2_VERIFIED_VERSION}"
    );
    Ok(())
}

pub(super) fn observe(patch: &Path) -> Result<(RoutingClassification, String)> {
    inspect(&VvpPatch::read(patch)?)
}

fn inspect(patch: &VvpPatch) -> Result<(RoutingClassification, String)> {
    let destinations: Vec<_> = patch.cc1_destinations()?.into_iter().collect();
    let evidence = format!(
        "Vaporizer2 .vvp: modulation sources ModWheel and CustomModulator1 (linked to CC1 by the factory ModWheelPermaLink), active destinations [{}], followed through the matrix, LFOs and MSEGs. Scope: preset routing and the machine-wide MIDI settings at build time.",
        destinations.join(", ")
    );
    Ok((super::classification(patch.cc1()?), evidence))
}

#[cfg(test)]
mod tests;
