# ADR 0034: `patch-catalog/` を `cache/`・`portable/`・`measurements/` に分ける

- 状態: 採用
- 決定者: user（別の PC へ持って行けば再計測しなくて済むファイル・そこから生成するファイル・計測のためだけで持って行かない
  ファイルの 3 種類に分け、`patch-catalog/` の下に 3 つの dir を置く。名前は `cache/`・`portable/`・`measurements/`。
  `patch-` を重ねない）。どの file をどの dir に入れるかは AI の設計
- 関連: [0032](0032-per-plugin-catalog-files.md) / [0033](0033-measurements-feed-portable-and-catalog.md)

## 決定

`%LOCALAPPDATA%\clap-mml-render-tui\patch-catalog\` の下:

| dir | 中身 | 構築の扱い |
|---|---|---|
| `cache/` | `catalog.json`・`cc1.json`・`sources.json`・`surge-fx-param-layouts.json`・`patch-pitch-tracking*.json` | 毎回書き直す |
| `portable/` | plugin ごとの同梱・手動導入の file（[0032](0032-per-plugin-catalog-files.md)） | 毎回丸ごと入れ替える |
| `measurements/` | 計測の種類ごとの JSONL（[0033](0033-measurements-feed-portable-and-catalog.md)） | 追記だけ |

`cache/` の file を読む兄弟 repo（play-server の `sources.json`・`surge-fx-param-layouts.json`、cat-smf-editor の
`catalog.json`・`patch-pitch-tracking.json`）も同じパスを読む。cat-plugin-player・repl-plugin-player は tui-core の
`CACHE_RELATIVE_PATH` を使う。

## 理由

- 別の PC へ持って行くのが `portable/` 1 つだけだと dir の構成で分かる（user の要件）
- 名前は 3 つとも役割で付ける。plugin ごとに分かれていることは `portable/` の中の `instrument/`・`effect/`・`sfz/` で分かる（user の判断）
- `patch-pitch-tracking*.json` は HTTP で取り直せるので `cache/` に入れる
- `measurements/` を `patch-catalog/` の中に置いても、構築が入れ替えるのは `cache/`・`portable/` だけなので計測は消えない

## 却下した案

| 案 | 却下理由 |
|---|---|
| 生成物を `patch-catalog/` 直下に残し、`portable/`・`measurements/` だけ dir にする | 兄弟 repo を直さずに済むが、3 種類が同じ形で並ばない |
| `by-plugin/` の名前のまま | 他の 2 つは役割の名前で、これだけ作りの名前になる |
| `export/` | 構築の書き出し先であると同時に取り込み元でもあり、書き出すだけに読める |
| 計測データを `patch-catalog/` の外（`patch-measurements/`）に置き続ける | 3 種類のうち 1 つだけ別の場所になる |
