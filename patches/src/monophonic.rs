//! 和音を弾けない（単音と分かっている）chord の音色を選ぶ照合。
//!
//! 単音かどうかの判定をどこから得るかは、呼び出し側が持つ。

use crate::{normalize_user_role_presets, roles::RoleRules, PatchRole, PatchRoleInput};

/// 選んだ音色の `selector_category` に入れる印。[`crate::PatchRoleIndex::build`] がこれを lead にする。
///
/// 元の category を上書きするので、印は [`monophonic_chord_indices`] で選んだ後に付ける。
/// 先に付けると、category だけで chord になっていた音色を選べない。
pub const MONOPHONIC: &str = "monophonic";

/// 照合する 1 音色。
pub struct MonophonicCandidate<'a> {
    /// 単音と分かっているか。判定が無い音色は `false`。
    pub mono: bool,
    pub role: PatchRoleInput<'a>,
}

/// 単音と分かっていて、かつ chord に入る音色の index（昇順）。
///
/// `user_presets` は画面が索引を組むときと同じ物を渡す。省くと、ユーザーの正規表現で
/// chord に入った単音の音色が残り、bass などへ入れた音色まで選ばれる。
///
/// [`crate::PatchRoleIndex`] で引かないのは、display を key にするので、別 plugin に同じ display が
/// あると分類が混ざるため。
pub fn monophonic_chord_indices(
    candidates: &[MonophonicCandidate<'_>],
    user_presets: &[(String, String)],
) -> Vec<usize> {
    let rules = RoleRules::new(&normalize_user_role_presets(user_presets.to_vec()));
    candidates
        .iter()
        .enumerate()
        .filter(|(_, candidate)| candidate.mono)
        .filter(|(_, candidate)| rules.role_of(candidate.role) == PatchRole::Chord)
        .map(|(index, _)| index)
        .collect()
}

#[cfg(test)]
mod tests;
