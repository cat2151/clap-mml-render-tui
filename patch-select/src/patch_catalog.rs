//! 音色 selector が表示・検索・整列に使う catalog。

mod from_patch_load;

pub(crate) use from_patch_load::patch_has_builtin_effects;
pub use from_patch_load::{host_patch_catalog, HostPatchCatalog};

use cmrt_patches::PatchRoleInput;

/// selector が受け取る、plugin 非依存の音色一覧スナップショット。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PatchCatalogSnapshot {
    /// バックグラウンド収集中。selector を開く要求は完了後の open 予約になる。
    #[default]
    Loading,
    /// 収集済みのselector行。空なら選べる音色がない。
    Ready(Vec<PatchCatalogEntry>),
    /// 収集に失敗した理由。selector を開こうとしたときに表示する。
    Error(String),
}

/// plugin固有情報をserver側で解釈済みにした、selector向けの中立な表現。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatchCatalogEntry {
    display: String,
    normalized_display: String,
    plugin_sort_key: String,
    selector_category: Option<String>,
    normalized_selector_category: Option<String>,
    /// 単音と分かっているか。判定が無い音色は `false`。
    known_mono: bool,
    /// `known_mono` の行の、lead へ移す印を付ける前の category。
    unmarked_category: Option<String>,
    /// この行へまとめた同じ音の patch の件数（自身を含む）。まとめていなければ 1。
    merged_count: usize,
    /// まとめた patch の名前。別名でも検索できるよう、絞り込みの対象にする。
    merged_names: Vec<String>,
    /// 音色そのものに reverb などの effect が入っているか。分からない音色は `true`（勝手に effect を足さない側）。
    has_builtin_effects: bool,
}

impl PatchCatalogEntry {
    pub fn from_display(display: String) -> Self {
        let normalized_display = display.to_lowercase();
        Self::new(display, normalized_display, String::new(), None)
    }

    pub fn new(
        display: String,
        normalized_display: String,
        plugin_sort_key: String,
        selector_category: Option<String>,
    ) -> Self {
        let selector_category = selector_category.filter(|category| !category.trim().is_empty());
        let normalized_selector_category = selector_category.as_deref().map(str::to_lowercase);
        Self {
            display,
            normalized_display,
            plugin_sort_key: plugin_sort_key.to_lowercase(),
            selector_category,
            normalized_selector_category,
            known_mono: false,
            unmarked_category: None,
            merged_count: 1,
            merged_names: Vec::new(),
            has_builtin_effects: true,
        }
    }

    /// 音色そのものが effect を持つかを付ける。値の由来は play server の判定で、ここでは解釈しない。
    pub fn with_builtin_effects(mut self, has_builtin_effects: bool) -> Self {
        self.has_builtin_effects = has_builtin_effects;
        self
    }

    pub fn has_builtin_effects(&self) -> bool {
        self.has_builtin_effects
    }

    /// Apply host-verified category metadata without losing aliases/effect flags.
    pub fn with_selector_category(mut self, category: String) -> Self {
        self.unmarked_category = self.known_mono.then(|| category.clone());
        self.set_category(Some(category));
        self
    }

    /// 単音と分かっている行にする。`unmarked_category` は lead へ移す印を付ける前の category。
    /// 印は [`crate::monophonic::mark_monophonic`] が付け直す。
    pub fn with_known_mono(mut self, unmarked_category: Option<String>) -> Self {
        self.known_mono = true;
        self.unmarked_category = unmarked_category;
        self
    }

    pub(crate) fn is_known_mono(&self) -> bool {
        self.known_mono
    }

    pub(crate) fn set_category(&mut self, category: Option<String>) {
        self.normalized_selector_category = category.as_deref().map(str::to_lowercase);
        self.selector_category = category;
    }

    pub(crate) fn restore_unmarked_category(&mut self) {
        if self.known_mono {
            self.set_category(self.unmarked_category.clone());
        }
    }

    /// 分類索引へ渡す形。
    pub(crate) fn role_input(&self) -> PatchRoleInput<'_> {
        PatchRoleInput {
            display: &self.display,
            normalized_display: &self.normalized_display,
            selector_category: self.selector_category(),
            plugin: Some(&self.plugin_sort_key),
        }
    }

    /// 同じ音の patch をこの行へまとめた件数と名前を付ける。
    pub fn with_merged(mut self, count: usize, names: Vec<String>) -> Self {
        self.merged_count = count;
        self.merged_names = names;
        self
    }

    pub fn merged_count(&self) -> usize {
        self.merged_count
    }

    pub(crate) fn merged_names(&self) -> &[String] {
        &self.merged_names
    }

    pub fn display(&self) -> &str {
        &self.display
    }

    pub(crate) fn normalized_display(&self) -> &str {
        &self.normalized_display
    }

    pub fn plugin_sort_key(&self) -> &str {
        &self.plugin_sort_key
    }

    pub fn selector_category(&self) -> Option<&str> {
        self.selector_category.as_deref()
    }

    /// Categoryなしを末尾へ送り、残りをCategory / plugin / patch名の順で整列する。
    pub(crate) fn selector_sort_key(&self) -> (bool, &str, &str, &str) {
        (
            self.normalized_selector_category.is_none(),
            self.normalized_selector_category.as_deref().unwrap_or(""),
            &self.plugin_sort_key,
            &self.normalized_display,
        )
    }

    pub(crate) fn normalized_selector_category(&self) -> Option<&str> {
        self.normalized_selector_category.as_deref()
    }
}

/// selector が見せる順に整列する。`preset_rank`（[`crate::preset_rank`] の値）の順を最上位にし、
/// 同じ順位の中は Category 無しを末尾へ送り、残りを Category / plugin / patch 名の順にする。
pub fn sort_for_selector(
    entries: &mut [PatchCatalogEntry],
    preset_rank: impl Fn(&PatchCatalogEntry) -> usize,
) {
    let mut keyed: Vec<_> = entries
        .iter()
        .map(|entry| (preset_rank(entry), entry.clone()))
        .collect();
    keyed.sort_by(|(left_rank, left), (right_rank, right)| {
        (left_rank, left.selector_sort_key()).cmp(&(right_rank, right.selector_sort_key()))
    });
    for (slot, (_, entry)) in entries.iter_mut().zip(keyed) {
        *slot = entry;
    }
}
