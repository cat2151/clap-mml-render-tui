//! selector の行へ、単音と分かっている chord の音色を lead へ移す印を付ける。

use cmrt_patches::monophonic::{monophonic_chord_indices, MonophonicCandidate, MONOPHONIC};

use crate::PatchCatalogEntry;

/// 印を `user_presets` に合わせて付け直す。分類索引は、この後に作り直すこと。
pub fn mark_monophonic(entries: &mut [PatchCatalogEntry], user_presets: &[(String, String)]) {
    for entry in entries.iter_mut() {
        entry.restore_unmarked_category();
    }
    let moved = {
        let candidates: Vec<_> = entries
            .iter()
            .map(|entry| MonophonicCandidate {
                mono: entry.is_known_mono(),
                role: entry.role_input(),
            })
            .collect();
        monophonic_chord_indices(&candidates, user_presets)
    };
    for index in moved {
        entries[index].set_category(Some(MONOPHONIC.to_string()));
    }
}

#[cfg(test)]
mod tests;
