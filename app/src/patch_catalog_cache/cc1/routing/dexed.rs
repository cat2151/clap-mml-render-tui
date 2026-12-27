use anyhow::{ensure, Context, Result};
use xmltree::{Element, XMLNode};

/// CC1 の行き先を入り切りする parameter。全部切なら、range の値によらず CC1 は何も動かさない。
const WHEEL_DESTINATIONS: [&str; 3] = ["modWheelPitch", "modWheelAmp", "modWheelEgBias"];

pub(super) fn wheel_without_cc1(xml: &str) -> Result<String> {
    let state = Element::parse(xml.as_bytes())?;
    let parameters = state
        .get_child("parameters")
        .context("Dexed state has no parameters")?;
    let mut evidence = Vec::new();
    for id in WHEEL_DESTINATIONS {
        let value = parameters
            .children
            .iter()
            .filter_map(XMLNode::as_element)
            .find(|parameter| parameter.attributes.get("id").map(String::as_str) == Some(id))
            .and_then(|parameter| parameter.attributes.get("value"))
            .with_context(|| format!("Dexed {id} is missing"))?;
        ensure!(
            value.parse::<f64>()? == 0.0,
            "Dexed initialized {id}={value} requires audio verification"
        );
        evidence.push(format!("{id}={value}"));
    }
    Ok(evidence.join(", "))
}

#[cfg(test)]
mod tests;
