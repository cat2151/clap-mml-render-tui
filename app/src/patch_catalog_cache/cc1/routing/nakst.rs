use std::path::Path;

use anyhow::{bail, ensure, Result};
use cmrt_core::{AltitudeState, ApricotState, ALTITUDE_STATE_VERSION, APRICOT_STATE_VERSION};
use cmrt_tui_core::patch_catalog_cache::cc1::RoutingClassification;

pub(super) const ALTITUDE: &str = "nakst.Altitude";
pub(super) const APRICOT: &str = "nakst.Apricot";

#[derive(Clone, Copy, Debug)]
pub(super) enum Synth {
    Altitude,
    Apricot,
}

/// state に版は入っていないので、形を確かめた版かどうかは plugin の版で決める。
pub(super) fn verified_synth(id: &str, version: &str) -> Result<Synth> {
    let (synth, verified) = match id {
        ALTITUDE => (Synth::Altitude, ALTITUDE_STATE_VERSION),
        APRICOT => (Synth::Apricot, APRICOT_STATE_VERSION),
        _ => bail!("{id} is not a nakst synth"),
    };
    ensure!(
        version == verified,
        "{id} {version}: CC1 routing is verified only for {verified}"
    );
    Ok(synth)
}

impl Synth {
    pub(super) fn observe(
        self,
        bundle: &str,
        patch: &str,
    ) -> Result<(RoutingClassification, String)> {
        let id = match self {
            Self::Altitude => ALTITUDE,
            Self::Apricot => APRICOT,
        };
        let state = cmrt_patches::prepare_catalog_clap_patch_state(
            id,
            Path::new(bundle),
            Path::new(patch),
        )?;
        self.inspect(&state)
    }

    fn inspect(self, state: &[u8]) -> Result<(RoutingClassification, String)> {
        let (reach, evidence) = match self {
            Self::Altitude => {
                let state = AltitudeState::parse(state)?;
                (
                    state.cc1(),
                    format!(
                        "Altitude CLAP state: modulation source=12 (Mod Wheel), active destination parameter IDs {:?}, followed through Matrix, Math and Macro. Scope: preset routing.",
                        state.cc1_destinations()
                    ),
                )
            }
            Self::Apricot => {
                let state = ApricotState::parse(state)?;
                (
                    state.cc1(),
                    format!(
                        "Apricot CLAP state: modulation source=6 (Mod Wheel), active destination parameter IDs {:?}, followed through Matrix, LFOs and envelopes. Scope: preset routing.",
                        state.cc1_destinations()
                    ),
                )
            }
        };
        Ok((super::classification(reach), evidence))
    }
}

#[cfg(test)]
mod tests;
