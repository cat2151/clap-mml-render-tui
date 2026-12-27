# ADR 0037: 単音と分かっている chord の音色は lead に入れる

- 状態: 採用
- 決定者: user（モノフォニックが明らかな音色を chord から lead へ移すこと）。
  下の「決定」の 1〜5 と 7 は AI の提案で、user が承認した。6 と「作り」は AI の設計
- 関連: [0008](0008-voicing-per-patch.md)（単音かどうかの判定） /
  cat-plugin-player の ADR 0040（実測で旋律を弾ける打楽器を lead へ移す。同じ印の仕組み） /
  audio-plugin-keyboard の ADR 0011（和音の Mode の Rnd は chord role から選ぶ）

## 決定

1. 移すのは chord に分類された音色だけ。単音の bass・drum・etc などは元の role のままにする
2. 2 音まで鳴る duo の音色は chord のまま残す
3. 単音かどうかの判定が無い音色は chord のまま残す
4. 移した音色は、Lead の中の専用の欄 `monophonic` に入れる
5. user が Chord に足した正規表現に当たる音色も、単音なら lead に入れる。bass などに足した正規表現には従う
6. Surge XT の判定は、配布されている表（共有の表と訂正表）だけを見る。この PC で弾いて得た判定は分類に使わない
7. `monophonic` の欄の auto reverb の既定は `Medium Clear Hall`（brass・strings の既定と同じ）

cmrt・cat-plugin-player・repl-plugin-player・audio-plugin-keyboard の 4 アプリで同じ分類にする。

## 理由

- role は音色名と category で決まるので、`Bright Mono Brass` も chord に入る。和音の場面で選ばれると 1 音しか鳴らない
- 単音の bass は単音で正しい使い方なので、動かすと Bass 欄で探せなくなる
- 判定が無いことは単音の根拠にならない。外すと、調べていないだけの音色まで和音の候補から消える
- `brass` や `strings` の欄は Chord の下にあるので、Lead へ移した音色がそのまま入る欄が無い
- 正規表現は名前だけを見ていて、その音色が単音かどうかを知らない
- この PC で弾いて得た判定を使うと、それを読まないほかの 3 アプリと分類がずれる

## 作り

- 選ぶ規則は `cmrt-patches` の `monophonic_chord_indices` 1 か所に置く。選んだ音色の `selector_category` に印を入れ、
  分類がその印を見て lead にする
- **印は、元の category に戻す → 選び直す → 付ける、の順に、分類の索引を作るたびに付け直す。**
  印は元の category を上書きするので、先に付けると category だけで chord になっていた音色を選べず、
  戻さないと正規表現を消しても chord へ戻らない
- catalog の snapshot と patch selector の行の両方で付け直す。selector は正規表現を足したとき、
  snapshot を通さずに自分の行から索引を作る
- Surge XT の判定表は cmrt が取得して控え、ほかのアプリは控えを読むだけにする

## 却下した案

| 案 | 却下理由 |
|---|---|
| 和音を選ぶ側で単音を外す（grid sequencer の和音の行の作り） | ほかの画面とアプリに効かず、単音の音色は Chord 欄に残る |
| 音色名の `Mono` や `Solo` で見分ける | `Reed Organ` や `Fuzzbox` のように、名前からは単音と分からない音色がある |
| catalog を読んだ後に 1 回だけ印を付ける | 起動中に足した正規表現に当たる単音の音色が chord に入る |
| 分類の入力の型に単音かどうかの field を足す | その型を組み立てている全 repo の呼び出しを直すことになる |

## 結果

- 手元の catalog では chord の 13344 音色のうち 36 が lead へ移り、ほかの role の件数は変わらない
- 移した音色は、grid sequencer の arpeggio の行の候補にも入る
- 単音の音色が chord に残りうるのは、判定の無い Surge XT の音色と、単音の設定を読まない Sforzando・Floe の音色。
  0008 の「和音の行は poly と分かっている音色だけ」という絞り込みは、判定の無い Surge XT の音色を外すために今も要る
- cmrt を一度も起動していない PC には Surge XT の判定表が無いので、ほかの 3 アプリで Surge XT の単音の音色が chord に残る
- DAW が catalog を読み終える前にファイルの走査から作る索引には単音の情報が無く、移らない

## 番人テスト

- `patches/src/monophonic/tests.rs`: 移す音色と移さない音色の境目、別の音源に同じ display があるとき
- `tui-core/src/patch_load/known_mono/tests.rs`・`patch-select/src/monophonic/tests.rs`: 正規表現の追加と削除で付け直されること
- `app/src/patch_catalog_cache/tests/monophonic_roles.rs`（ignored、実 catalog）: 単音の chord だけが動き、ほかの role の件数が変わらないこと
