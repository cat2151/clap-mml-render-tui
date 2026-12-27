//! 単音と分かっている chord の音色へ、lead へ移す印を付ける。

use std::collections::BTreeMap;

use cmrt_patches::monophonic::{monophonic_chord_indices, MonophonicCandidate, MONOPHONIC};

use super::PatchCatalogSnapshot;

impl PatchCatalogSnapshot {
    /// 単音と分かっている音色（`audio_patches()` の index）を控える。
    /// 印は次の [`Self::rebuild_patch_roles`] で付く。
    pub fn set_known_mono(&mut self, indices: impl IntoIterator<Item = usize>) {
        self.restore_unmarked_categories();
        self.known_mono = indices
            .into_iter()
            .filter_map(|index| {
                self.pairs.get(index)?;
                let patch = self.audio_patches.get(index)?;
                Some((index, patch.selector_category.clone()))
            })
            .collect();
    }

    /// 単音と分かっている音色の index と、印を付ける前の category。role は問わない。
    pub fn known_mono(&self) -> &BTreeMap<usize, Option<String>> {
        &self.known_mono
    }

    /// 印を `user_presets` に合わせて付け直す。
    ///
    /// 印は元の category を上書きするので、戻してから選ぶ。戻さないと、正規表現を
    /// 消しても chord へ戻らず、bass などへ入れる正規表現も効かない。
    pub(super) fn remark_monophonic(&mut self, user_presets: &[(String, String)]) {
        self.restore_unmarked_categories();
        let moved: Vec<usize> = {
            let indices: Vec<usize> = self.known_mono.keys().copied().collect();
            let candidates: Vec<_> = indices
                .iter()
                .map(|&index| MonophonicCandidate {
                    mono: true,
                    role: self.role_input(index),
                })
                .collect();
            monophonic_chord_indices(&candidates, user_presets)
                .into_iter()
                .map(|candidate| indices[candidate])
                .collect()
        };
        for index in moved {
            self.audio_patches[index].selector_category = Some(MONOPHONIC.to_string());
        }
    }

    fn restore_unmarked_categories(&mut self) {
        for (&index, category) in &self.known_mono {
            self.audio_patches[index]
                .selector_category
                .clone_from(category);
        }
    }
}

#[cfg(test)]
mod tests;
