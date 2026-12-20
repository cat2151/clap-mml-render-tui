use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
};

use anyhow::{ensure, Context, Result};
use cmrt_tui_core::patch_catalog_cache::cc1::RoutingClassification;
use destination::Destination;
use xmltree::{Element, XMLNode};

mod destination;

const PLUGIN_ID: &str = "org.surge-synth-team.surge-xt";
const MOD_WHEEL: u32 = 6;
/// XML の `type` がこれでない parameter の変調は、本体が読み込み時に捨てる。
const FLOAT: &str = "2";
/// これより前の revision の音色では、本体が Global Volume の変調を読み込み時に捨てる。
const FIRST_REVISION_WITH_VOLUME_ROUTES: u8 = 21;

pub(super) fn observe(path: &Path) -> Result<(RoutingClassification, String)> {
    let path = cmrt_core::lexical_absolute(path)?;
    let state = cmrt_core::prepare_clap_patch_state(PLUGIN_ID, &path)?;
    // The validated sub3 header gives the XML length before the wavetables.
    let size = u32::from_le_bytes(state[4..8].try_into().unwrap()) as usize;
    let xml = std::str::from_utf8(&state[32..32 + size])?.trim_end_matches('\0');
    inspect(&Element::parse(xml.as_bytes())?)
}

/// 効いている変調の 1 行。
struct Route<'a> {
    scene: char,
    source: u32,
    target: &'a str,
}

fn inspect(preset: &Element) -> Result<(RoutingClassification, String)> {
    use RoutingClassification::*;
    let revision = preset
        .attributes
        .get("revision")
        .context("Surge FXP has no revision")?;
    ensure!(
        preset.name == "patch" && (9..=26).contains(&revision.parse::<u8>()?),
        "unverified Surge FXP revision {revision}"
    );
    ensure!(
        preset
            .get_child("formulae")
            .is_none_or(|formulae| elements(formulae).next().is_none()),
        "Surge FXP contains Formula scripts"
    );
    ensure!(
        preset.get_child("dawExtraState").is_none_or(|state| {
            state.get_child("midictrl_map").is_none()
                && state.get_child("customcontrol_map").is_none()
        }),
        "Surge FXP contains an embedded MIDI controller map"
    );
    let parameters = preset
        .get_child("parameters")
        .context("Surge FXP has no parameter list")?;
    let routes = routes(parameters, revision.parse()?)?;
    let targets: BTreeSet<_> = routes
        .iter()
        .filter(|route| route.source == MOD_WHEEL)
        .map(|route| route.target)
        .collect();
    let reached = Reached::from_cc1(&routes, &values(parameters));
    let classification = if targets.is_empty() {
        Unconnected
    } else if reached.direct_pitch {
        FixedPitchChange
    } else if reached.modulated_pitch {
        Vibrato
    } else {
        ensure!(
            reached.unclassified.is_empty(),
            "Surge FXP source=6 (CC1) has unclassified targets: {:?}",
            reached.unclassified
        );
        NonPitchRouting
    };
    let evidence = format!(
        "Surge FXP revision {revision}: modulation source=6 (Mod Wheel), active destinations {targets:?}; no Formula script or embedded controller map. Scope: preset routing."
    );
    Ok((classification, evidence))
}

fn routes(parameters: &Element, revision: u8) -> Result<Vec<Route<'_>>> {
    let mut routes = Vec::new();
    for parameter in elements(parameters) {
        let target = parameter.name.as_str();
        let is_dropped = parameter
            .attributes
            .get("type")
            .is_some_and(|kind| kind != FLOAT)
            || (target == "volume" && revision < FIRST_REVISION_WITH_VOLUME_ROUTES);
        if is_dropped {
            continue;
        }
        for route in elements(parameter).filter(|element| element.name == "modrouting") {
            let source = route
                .attributes
                .get("source")
                .context("Surge modulation has no source")?
                .parse()?;
            let depth = route
                .attributes
                .get("depth")
                .context("Surge modulation has no depth")?
                .parse::<f64>()?;
            ensure!(depth.is_finite(), "Surge modulation depth is not finite");
            let muted = route
                .attributes
                .get("muted")
                .map(|value| value.parse::<u8>())
                .transpose()?
                .unwrap_or(0);
            if depth == 0.0 || muted != 0 {
                continue;
            }
            routes.push(Route {
                scene: scene_of(target, route),
                source,
                target,
            });
        }
    }
    Ok(routes)
}

/// 変調元の scene。scene に属さない parameter では、変調の行が持つ。
fn scene_of(target: &str, route: &Element) -> char {
    let source_scene = route.attributes.get("source_scene").map(String::as_str);
    if target.starts_with("b_") || (!target.starts_with("a_") && source_scene == Some("1")) {
        'b'
    } else {
        'a'
    }
}

fn values(parameters: &Element) -> HashMap<&str, &str> {
    elements(parameters)
        .filter_map(|parameter| {
            let value = parameter.attributes.get("value")?;
            Some((parameter.name.as_str(), value.as_str()))
        })
        .collect()
}

#[derive(Default)]
struct Reached<'a> {
    direct_pitch: bool,
    /// 音程を動かしている変調の、動き方が変わる。
    modulated_pitch: bool,
    unclassified: BTreeSet<&'a str>,
}

impl<'a> Reached<'a> {
    /// LFO どうしの変調は循環し得る。
    fn from_cc1(routes: &[Route<'a>], values: &HashMap<&str, &str>) -> Self {
        let mut reached = Self::default();
        let mut visited = BTreeSet::new();
        let mut pending = vec![('a', MOD_WHEEL), ('b', MOD_WHEEL)];
        while let Some(modulator) = pending.pop() {
            if !visited.insert(modulator) {
                continue;
            }
            for route in routes
                .iter()
                .filter(|route| (route.scene, route.source) == modulator)
            {
                match destination::of(route.target, values) {
                    Some(Destination::Pitch) if route.source == MOD_WHEEL => {
                        reached.direct_pitch = true
                    }
                    Some(Destination::Pitch | Destination::PitchWobble) => {
                        reached.modulated_pitch = true
                    }
                    Some(Destination::Modulator(source)) => pending.push((route.scene, source)),
                    Some(Destination::Other) => {}
                    Some(Destination::CombTuning) if route.source == MOD_WHEEL => {}
                    Some(Destination::CombTuning) | None => {
                        reached.unclassified.insert(route.target);
                    }
                }
            }
        }
        reached
    }
}

fn elements(element: &Element) -> impl Iterator<Item = &Element> {
    element.children.iter().filter_map(XMLNode::as_element)
}

#[cfg(test)]
mod tests;
