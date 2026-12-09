use std::fmt::Write;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::kit::{control_changes, note_labels};
use crate::{ARCHIVE_NAME, SFZ_NAME};

pub(super) fn write(bundle: &Path) -> Result<()> {
    let mut readme = format!(
        "{SFZ_NAME}\n\n\
         この SFZ は AudioRealism のオリジナル TR-909 Sample Pack（{ARCHIVE_NAME}）から生成されました。\n\
         サンプルパックの説明と利用条件は、同梱の Readme.txt をご覧ください。\n\n\
         MIDI ノート番号（10 進数）\n\n\
         演奏ノート\n"
    );
    for (key, label) in note_labels() {
        writeln!(readme, "{key:>3}  {label}").unwrap();
    }

    readme.push_str(
        "\n基本音は、つまみが初期値と同じ録音を指すとき、ベロシティで11段階のAccent録音を選びます。\n\
         ベロシティ116〜127で最上位の録音（accent100）が鳴ります。\n\
         つまみが別の録音を指すときは、ベロシティでその録音の音量が変わります。\n\
         Flamの間隔はCC21、ShuffleのバリエーションはCC20で選べます。\n",
    );

    readme.push_str("\nMIDI Control Change（CC 番号と値は 10 進数、値の範囲は 0〜127）\n");
    let mut controls: Vec<_> = control_changes().collect();
    controls.sort_unstable_by_key(|&(cc, _, _)| cc);
    for (cc, label, default) in controls {
        writeln!(readme, "{cc:>3}  {label}（初期値 {default}）").unwrap();
    }

    let path = bundle.join("readme_sfz.txt");
    fs::write(&path, readme).with_context(|| format!("README を書き込めません: {}", path.display()))
}
