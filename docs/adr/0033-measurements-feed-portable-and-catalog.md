# ADR 0033: 時間のかかる計測は計測データに貯め、`portable/` と統合 catalog はそこから毎回作る

- 状態: 採用
- 決定者: user（計測は一度だけで、プログラムを変えても測り直さない、`portable/` は計測したものから作る、
  統合 catalog は `portable/` とその PC の走査結果から作る、
  種類ごとの JSONL で追記だけ、全種類を計測データに入れる、鍵は load 時間・SFZ 集計・drum kit が `(plugin_id, display)`
  で CC1 だけ plugin の version も含む、load 時間は目安なので version を見ない、計測データに無く `portable/` にある行は
  取り込んで測らない、両方にあれば計測データを優先する、測り直しは `--remeasure <種類>` で構築が file を消し、
  user に file を消させない、計測データの形を変えるときは Python script で一度だけ書き換える）。
  module の分け方、再利用しない値の基準、`portable/` の読めない file を飛ばすことは AI の設計
- 関連: [0032](0032-per-plugin-catalog-files.md) / [0034](0034-patch-catalog-layout.md)（置き場）

## 決定

1. 計測データの置き場は `patch-catalog/measurements/`（[0034](0034-patch-catalog-layout.md)）。種類ごとに 1 file の JSONL
   （`load.jsonl`・`sfz.jsonl`・`drum-kit.jsonl`・`cc1.jsonl`）で、1 行 = 鍵 + 値。構築は追記だけして消さない
   （`app/src/patch_catalog_cache/measurement_store.rs`）
2. `cmrt build-patch-catalog-cache` は次の順で進む（`app/src/patch_catalog_cache.rs` の `build_catalog`）
   1. plugin と音色置き場を走査し、音色一覧を作る
   2. 計測データと既存の `portable/` を読み、計測データに無い行を `portable/` から計測データへ追記する
   3. どちらにも無い行だけ測り、1 行ずつ計測データへ追記する
   4. 揃った値から `catalog.json`・`cc1.json`・`portable/` を書く
3. CC1 の鍵の version は、構築のたびに plugin を 1 回開いて descriptor から読む。開けない plugin の行は
   保存も計測もせず、判定失敗として `cc1.json` に書く
4. 次の値は持っていても使わず、測り直す: 2 回目の load が error で終わった行、kit なのに割当 note を抽出できなかった行
5. `--remeasure load|sfz|drum-kit|cc1`（複数可）で、その種類の計測データを消し、`portable/` からも取り込まずに全行を測る
6. 読めない `portable/` の file・行は飛ばして残りを使う

## 理由

- 実機の 36716 行では、load 計測を使い回しても CC1 の調査だけで約 35 分かかった。全種類を計測データに入れれば、
  プログラムを変えた後の構築は走査と書き出しだけになる（user の要件）
- 計測結果を `catalog.json` の行に持つと、catalog の形を変えたときに計測ごと作り直しになる
- 追記だけの JSONL は、中断しても書き終えた行が残る。中断時ログを別に持たなくてよい
- `portable/` を取り込み元にすると、別の PC へ `portable/` だけ持って行けば計測せずに統合 catalog ができる（user の要件）
- plugin が更新されると CC1 の割当が変わり得る。load 時間は目安なので version を見ない（user の判断）
- load の error は server や plugin の一時的な状態で起きることがあり、使い回すと直らない。drum kit の抽出失敗は、
  理由を catalog の注記に毎回出すために抽出し直す。どちらも件数が少なく、測り直しても構築は遅くならない
- 別の PC から持ってきた `portable/` の一部が壊れていても、残りの行は測らずに済む

## 却下した案

| 案 | 却下理由 |
|---|---|
| 測り直したい種類の file を user が手で消す | user の手を要る操作にしない（user の判断） |
| 実測で 1 分以上かかる段だけ計測データに入れる | 全種類を入れれば段ごとの線引きが要らない（user の判断） |
| `catalog.json` を計測の再利用元にし続ける | catalog の形を変えると計測ごと失う。`portable/` を別の PC から持ってきた場合を扱えない |
| CC1 も version を見ずに使い回す | plugin の更新で割当が変わった判定を使い続ける（user の判断） |
| 統合 catalog を `portable/` の file から読み直して組み立てる | `portable/` は文中のパスを相対に直してあり、戻すにはその PC の置き場を当て直す処理が要る。同じ値を計測データから直接組み立てれば足りる |

## 結果

- `portable/` から取り込んだ CC1 判定と load error の文中のパスは、置き場からの相対のまま計測データと `cc1.json` に入る
- `plugin_id` の無い plugin に音色の行があると、計測を始める前に構築が失敗する（0032 で `portable/` に書けない plugin）
- `display` は置き場の dir 名を含むことがあり（Sforzando）、別の PC で置き場の dir 名が違うとその行は引けず、測り直しになる

## 番人テスト

- `app/src/patch_catalog_cache/measurement_reuse/tests.rs`: 手で並べた計測データ・`portable/` の値・音色一覧で、
  計測関数がどちらにも無い行（CC1 は version 違いも）にだけ呼ばれること、`--remeasure cc1` で CC1 だけ全行が測られること
- `app/src/patch_catalog_cache/portable/reader/tests.rs`: `portable/` に書いた行が計測データの鍵と値で読めること
- `app/src/patch_catalog_cache/catalog_rows/tests.rs`: 組み立てた行が `CacheFile` として読めること
