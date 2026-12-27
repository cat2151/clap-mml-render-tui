//! 表示パスの階層を近い順に遡る、Role・Drum部位・labelの判定。

use super::{
    condition::Condition, PatchRole, PatchRoleInput, PatchRolePreset, BUILTIN_PRESETS, CASCADE,
};
use crate::{monophonic::MONOPHONIC, pitch_tracking::PITCHED_PERCUSSION};

/// 1音色ずつRoleを決める、compile済みの規則。
pub(crate) struct RoleRules {
    cascade: [CompiledRole; CASCADE.len()],
    pub(super) builtin_conditions: Vec<(&'static PatchRolePreset, Condition)>,
}

impl RoleRules {
    /// `user_presets`は[`super::normalize_user_role_presets`]を通した物。
    pub(crate) fn new(user_presets: &[(String, String)]) -> Self {
        Self {
            cascade: CASCADE.map(|role| CompiledRole::new(role, user_presets)),
            builtin_conditions: BUILTIN_PRESETS
                .iter()
                .map(|preset| (preset, Condition::compile(preset.pattern)))
                .collect(),
        }
    }

    pub(crate) fn role_of(&self, entry: PatchRoleInput<'_>) -> PatchRole {
        let normalized_display = without_ignored_levels(entry.normalized_display);
        let fallback = PatchRoleInput {
            normalized_display: &normalized_display,
            ..entry
        };
        self.decide(&levels(entry), fallback).0
    }

    /// Role、それを決めた階層、印でleadへ移したときの欄。
    pub(super) fn decide<'a>(
        &self,
        levels: &[&'a str],
        fallback: PatchRoleInput<'_>,
    ) -> (PatchRole, Option<&'a str>, Option<&'static str>) {
        let (role, decided_by) = classify_role(levels, fallback, &self.cascade);
        let moved_label = moved_to_lead_label(role, fallback, &self.builtin_conditions);
        let role = moved_label.map_or(role, |_| PatchRole::Lead);
        (role, decided_by, moved_label)
    }
}

struct CompiledRole {
    role: PatchRole,
    alternatives: Vec<Condition>,
}

impl CompiledRole {
    fn new(role: PatchRole, user_presets: &[(String, String)]) -> Self {
        let alternatives = BUILTIN_PRESETS
            .iter()
            .filter(|preset| preset.role == role)
            .map(|preset| preset.pattern)
            .chain(
                user_presets
                    .iter()
                    .filter(move |(key, _)| PatchRole::from_key(key) == role)
                    .map(|(_, pattern)| pattern.as_str()),
            )
            .map(Condition::compile)
            .collect();
        Self { role, alternatives }
    }

    fn matches(&self, entry: PatchRoleInput<'_>) -> bool {
        self.alternatives
            .iter()
            .any(|condition| condition.matches(entry))
    }

    fn matches_text(&self, plugin: Option<&str>, text: &str) -> bool {
        self.alternatives
            .iter()
            .any(|condition| condition.matches_text(plugin, text))
    }
}

/// 楽器の根拠にしない表示パスの階層（小文字）。作者名が楽器語に当たるもの。
///
/// `\bsax`が作者名`Jeff Saxe`に当たり、その作者のdrumやclavまでsaxになるため。
const IGNORED_LEVELS: [&str; 1] = ["jeff saxe"];

/// 分類で見る階層。selector category、patch名、その上のフォルダを1つずつ遡る順。
///
/// 表示パスはフォルダと音色名を含むので、全体へ一度に当てると`Brass/Sax/...`のsaxが
/// cascadeで先のbrassに負ける。categoryはpatch名より先に置く。categoryを持つpluginの
/// patch名は`Leads/Synth Guitar`や`Basses/Hate`のように用途と違う語を含みやすい。
pub(super) fn levels<'a>(entry: PatchRoleInput<'a>) -> Vec<&'a str> {
    let mut levels: Vec<&str> = entry.selector_category.into_iter().collect();
    levels.extend(
        entry
            .normalized_display
            .rsplit('/')
            .filter(|level| !IGNORED_LEVELS.contains(level)),
    );
    levels
}

/// 階層で決まらなかったときに、表示名全体とcategoryへ当てる入力。無視する階層は除く。
pub(super) fn without_ignored_levels(normalized_display: &str) -> String {
    normalized_display
        .split('/')
        .filter(|level| !IGNORED_LEVELS.contains(level))
        .collect::<Vec<_>>()
        .join("/")
}

/// Roleと、それを決めた階層。階層で決まらなければ階層は`None`。
fn classify_role<'a>(
    levels: &[&'a str],
    fallback: PatchRoleInput<'_>,
    cascade: &[CompiledRole],
) -> (PatchRole, Option<&'a str>) {
    let (triggered, roles) = cascade
        .split_first()
        .expect("classification cascade contains Triggered");
    debug_assert_eq!(triggered.role, PatchRole::Triggered);
    // 音色自身が鳴らすarpやsequenceは楽器の種類ではないので、どの階層に現れても最優先。
    if triggered.matches(fallback) {
        return (PatchRole::Triggered, None);
    }
    for level in levels {
        if let Some(compiled) = roles
            .iter()
            .find(|compiled| compiled.matches_text(fallback.plugin, level))
        {
            return (compiled.role, Some(level));
        }
    }
    // 複数termのユーザー規則は、階層やcategoryをまたいでAND一致できる。
    let role = roles
        .iter()
        .find(|compiled| compiled.matches(fallback))
        .map_or(PatchRole::Etc, |compiled| compiled.role);
    (role, None)
}

/// Roleを決めた階層があればその中だけで、無ければ表示名全体とcategoryで探す。
pub(super) fn builtin_label_within_role(
    decided_by: Option<&str>,
    fallback: PatchRoleInput<'_>,
    role: PatchRole,
    builtin_conditions: &[(&PatchRolePreset, Condition)],
) -> Option<&'static str> {
    builtin_conditions
        .iter()
        .find(|(preset, condition)| {
            preset.role == role
                && match decided_by {
                    Some(level) => condition.matches_text(fallback.plugin, level),
                    None => condition.matches(fallback),
                }
        })
        .map(|(preset, _)| preset.label)
}

/// categoryが「名前でなく別の根拠でleadへ移した」印のとき、leadの中の欄。印でなければ`None`。
///
/// 印は名前にもユーザー定義presetにも負けない。Triggeredだけは印より優先する。
fn moved_to_lead_label(
    role: PatchRole,
    fallback: PatchRoleInput<'_>,
    builtin_conditions: &[(&PatchRolePreset, Condition)],
) -> Option<&'static str> {
    if role == PatchRole::Triggered {
        return None;
    }
    let category = fallback.selector_category?;
    if category.eq_ignore_ascii_case(MONOPHONIC) {
        return Some(MONOPHONIC);
    }
    category
        .eq_ignore_ascii_case(PITCHED_PERCUSSION)
        .then(|| pitched_percussion_label(fallback, builtin_conditions))
}

/// 実測で移した打楽器の欄。名前で楽器が分かるmallet・bellは、その欄を優先する。
fn pitched_percussion_label(
    fallback: PatchRoleInput<'_>,
    builtin_conditions: &[(&PatchRolePreset, Condition)],
) -> &'static str {
    let by_name = PatchRoleInput {
        selector_category: None,
        ..fallback
    };
    builtin_label_within_role(None, by_name, PatchRole::Lead, builtin_conditions)
        .filter(|label| matches!(*label, "mallet" | "bell"))
        .unwrap_or(PITCHED_PERCUSSION)
}
