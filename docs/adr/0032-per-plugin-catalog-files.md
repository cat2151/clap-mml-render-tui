# ADR 0032: catalog 構築で、plugin ごとに同梱と手動導入を分けた file も書く

- 状態: 採用
- 決定者: user（plugin ごとに同梱と手動導入を別 file にする、統合 catalog も残して両方を同じ構築で作る、
  時間のかかる計測も plugin 別 file に含める、対象は CLAP の instrument と effect、Sforzando は sfz library 単位で
  手動導入を持たない、各 plugin の Documents 等の user 置き場は走査しない、将来は読み手を plugin 別 file へ切り替える、
  名前は user 自作と区別できない「user 追加」でなく「手動導入」（3rd party を user が手作業で入れた物）、
  `portable/` はフルパスや機種に依存した情報を持たず、別の PC へ持って行っても使える形にする、
  運用では `portable/` から統合 catalog をパスや機種の情報つきで作る流れにする、
  load 時間は別の PC でも比例するので目安として残す、sample の総バイト数は機種に依存しないので残す）。
  file の置き場と形、`manually-installed.json` を 0 件でも書くこと、dir ごとの作り直し、文中のパスを相対に直すことは AI の設計
- 関連: [0005](0005-mixed-catalog-on-by-default.md) / [0013](0013-server-owned-audio-plugin-abstraction.md) /
  [0015](0015-sforzando-shared-catalog.md) / play-server `docs/adr/0028-preset-origin-official-list.md`（判定の規則） /
  [0034](0034-patch-catalog-layout.md)（置き場）

## 決定

1. `cmrt build-patch-catalog-cache` は `catalog.json`・`cc1.json` を書いた後、同じ行の集まりから
   `patch-catalog/portable/` を書く（`app/src/patch_catalog_cache/portable.rs`）
   - `instrument/<plugin 名>/{bundled,manually-installed}.json`・`effect/<plugin 名>/{bundled,manually-installed}.json`
   - `sfz/<library 名>.json`（Sforzando。`instrument/Sforzando/` は作らない）
2. 行が 1 件以上ある plugin では `manually-installed.json` を 0 件でも書く
3. パスを書かない。plugin は `name` と `plugin_id` だけで指す（`plugin_path`・`base`・`dirs`・`source_notices` を書かない）
   - instrument と sfz の 1 行は、`catalog.json` の 1 行（`CachedPatch`）に、その行の CC1 判定を `cc1` として足した形。
     load 時間・`sfz_sample_bytes` も含む。effect の 1 行は preset の識別子と表示名だけ
   - 行の文中（load error・CC1 判定）の音色置き場のパスは、`display` と同じ基点（`PatchBase`）からの相対に直す
   - `plugin_id` の無い plugin と、`display` が絶対パスの行（`PatchBase::None`）があれば構築を失敗させる
4. 同梱か手動導入かは server の `preset_origin(plugin_id, display)` が決める。TUI は plugin 名で分岐しない
5. 構築のたびに `portable/` を一時 dir に書いてから丸ごと入れ替える
6. 読み手（TUI・cat-plugin-player・repl-plugin-player・server の `sources.json`）は統合 catalog のまま

## 理由

- 同梱と手動導入が別 file のほうが user のメンタルモデルに合う（user の判断）
- `portable/` が別の PC でも使えれば、計測済みの値を持ち運べる（user の判断）。load 時間は PC が変わっても
  音色どうしの比は保たれるので目安になる（user の判断）
- 行は `CachedPatch` と同じ field 名なので、`CachedPatch` として deserialize できる。統合 catalog を作り直すときに
  行の形を作り直さずに済む
- plugin を path で指すと別の PC で同じ plugin を見つけられないので、`plugin_id` の無い plugin は書けない
- 統合 catalog と plugin 別 file を同じ行の集まりから書くので、plugin 別 file 全部の和が `catalog.json` と一致する
- `manually-installed.json` が 0 件でもあれば、「手動導入が無い」と「数えていない」を file の有無で区別できる（0005 と同じ考え方）
- 丸ごと入れ替えるので、catalog から外した plugin の file が古いまま残らない
- 計測を plugin 別 file のために測り直さない。統合 catalog と同じ計測値を写す（計測値の出どころは [0033](0033-measurements-feed-portable-and-catalog.md)）

## 却下した案

| 案 | 却下理由 |
|---|---|
| plugin のパスも書き、読む側で無視する | 公開や別の PC へのコピーで手元のパスが漏れる。user の要件は「フルパスが無い」こと |
| load 時間・load error・`sfz_sample_bytes` を機種依存として除く | load 時間は別の PC でも目安になり、総バイト数は機種に依存しない（user の判断） |
| 計測値をそのままにして、文字列中のドライブ名だけ伏せ字にする | 伏せ字では別の PC で置き場を当て直せない。基点からの相対なら `display` と同じ規則で読める |
| 統合 catalog をやめて plugin 別 file だけにする | 読み手 4 つを同時に切り替えることになる。user が統合 catalog を残すと決めた |
| 同梱かどうかを TUI で判定する | plugin 名で分岐する知識が TUI に入る（0013） |
| 同梱かどうかを `catalog.json` の各行の field にする | 読み手全部の format が変わる。要求は file を分けること |
| file ごとに atomic 置換する（`cache_writer::write_bytes`） | 消えた plugin の file を消せない |
| effect にも load 計測・render 調査を足す | 今も無く、同梱か手動導入かを分けて見る目的に要らない |
| 構築 command に plugin 別 file を作るかの flag を足す | 常に両方作るので切り替えが要らない |

## 結果

- 行が 1 件も無い plugin（effect なら preset 0 件）は file を作らない。行が無いと sfz 扱いかどうかを決められないため
- plugin 名・library 名のうち Windows の file 名に使えない文字は `_` にし、末尾の `.`・空白を落とす。
  別の plugin が同じ file 名になったら構築を失敗させる（`catalog.json`・`cc1.json` は書き終わった後なので計測は失われない）

## 番人テスト

`app/src/patch_catalog_cache/portable/tests.rs`。実機の catalog を使わず、plugin を手で並べた `CacheFile` を渡す（0005 の罠）。
実機の catalog に掛ける ignored test `installed_catalog_splits_into_files_without_loss` は
`CMRT_TEST_CATALOG_CACHE` に `catalog.json` のパスを渡したときだけ走り、一時 dir に書いて、plugin のパス・置き場が
どの file にも残らないことを確かめる。
