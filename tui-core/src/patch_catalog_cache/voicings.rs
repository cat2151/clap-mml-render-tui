//! catalog に保存する mono/poly 情報を、音色の行と plugin 一覧から組む。

use std::collections::BTreeMap;

use cmrt_runtime::CatalogPlugin;

use crate::patch_plugins::PatchPlugins;

/// voicing を catalog の値で決める plugin の音色だけを返す。
pub fn collect_patch_voicings(
    plugins: &[CatalogPlugin],
    patches: &[cmrt_core::AudioPatch],
) -> BTreeMap<String, cmrt_realtime_play::PatchVoicing> {
    let patch_plugins = PatchPlugins::from_catalog(plugins.to_vec());
    patches
        .iter()
        .filter_map(|patch| {
            let info = patch_plugins.audio_info_for_ref(&patch.reference).ok()?;
            if info.voicing_source() != cmrt_core::PluginVoicingSource::CatalogMetadata {
                return None;
            }
            let voicing = match patch.voicing {
                cmrt_core::PatchVoicingHint::Known { voicing } => local_voicing(voicing),
                cmrt_core::PatchVoicingHint::ExternalLookup { .. } => return None,
            };
            Some((patch.reference.display.clone(), voicing))
        })
        .collect()
}

fn local_voicing(voicing: cmrt_core::AdapterPatchVoicing) -> cmrt_realtime_play::PatchVoicing {
    match voicing {
        cmrt_core::AdapterPatchVoicing::Mono => cmrt_realtime_play::PatchVoicing::Mono,
        cmrt_core::AdapterPatchVoicing::Poly => cmrt_realtime_play::PatchVoicing::Poly,
        cmrt_core::AdapterPatchVoicing::Unknown => cmrt_realtime_play::PatchVoicing::Unknown,
    }
}
