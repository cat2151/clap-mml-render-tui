//! catalog の mono/poly 情報。保存する表を組み、読んだ表から単音の音色を選ぶ。

use std::collections::BTreeMap;

use cmrt_runtime::CatalogPlugin;

use crate::patch_load::PatchCatalogSnapshot;
use crate::patch_plugins::PatchPlugins;
use crate::voicing_layers::VoicingLayers;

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

/// 単音と分かっている音色の、`audio_patches()` での index。判定の無い音色は含めない。
pub(super) fn known_mono_indices(
    snapshot: &PatchCatalogSnapshot,
    patch_voicings: &BTreeMap<String, cmrt_realtime_play::PatchVoicing>,
    layers: &VoicingLayers,
) -> Vec<usize> {
    let plugins = snapshot.patch_plugins();
    snapshot
        .audio_patches()
        .iter()
        .enumerate()
        .filter(|(_, patch)| {
            let display = &patch.reference.display;
            let voicing = plugins
                .audio_info_for_ref(&patch.reference)
                .ok()
                .and_then(|info| match info.voicing_source() {
                    cmrt_core::PluginVoicingSource::ExternalLookup => layers.published(display),
                    cmrt_core::PluginVoicingSource::CatalogMetadata => {
                        patch_voicings.get(display).copied()
                    }
                    cmrt_core::PluginVoicingSource::AssumePoly => None,
                });
            voicing == Some(cmrt_realtime_play::PatchVoicing::Mono)
        })
        .map(|(index, _)| index)
        .collect()
}

fn local_voicing(voicing: cmrt_core::AdapterPatchVoicing) -> cmrt_realtime_play::PatchVoicing {
    match voicing {
        cmrt_core::AdapterPatchVoicing::Mono => cmrt_realtime_play::PatchVoicing::Mono,
        cmrt_core::AdapterPatchVoicing::Poly => cmrt_realtime_play::PatchVoicing::Poly,
        cmrt_core::AdapterPatchVoicing::Unknown => cmrt_realtime_play::PatchVoicing::Unknown,
    }
}
