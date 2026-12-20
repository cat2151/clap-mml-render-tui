# ADR 0035: `portable/` を cat-music-patterns で共有し、統合 catalog が無い PC では取得して変換するだけにする

- 状態: 採用
- 決定者: user（`portable/` を cat-music-patterns の checkout へ配置するサブコマンドを作り、commit・push は user がする。
  配置先は引数でなく config.toml に書いた checkout のフルパスで決め、生成される config.toml の例は `c:/cat-music-patterns`。
  項目が無い・空ならエラーにして項目名と例を出す。別の PC では 4 アプリ（cmrt・cat-plugin-player・repl-plugin-player・cat-smf-editor）が、
  local に `portable/` が無ければ cat-music-patterns から取得するだけで音色一覧を使え、計測しない。取得の機能は cmrt 側の crate に持たせ
  4 アプリはそれを呼ぶだけ。版が違う音色・`portable/` に無い音色は判定なしで一覧に出す。測りたいときだけ user が構築を走らせる）。
  user が承認した AI 提案: dir 名 `cmrt-portable/`、サブコマンド名 `cmrt export-portable`、目次 `index.json`、当初の置き場 `cmrt-tui-core`、
  統合 catalog が無いときだけ走らせること、Dexed の `manually-installed.json`（約 39MB）も載せること、
  cat-plugin-player の Surge XT 用 catalog の fallback を残すこと。
  取得・変換を専用 crate へ移し、変更が画面テストの再リンクに波及しないようにする提案も user が承認した。
  それ以外（変換の規則、取得元の差し替え口、失敗時の扱い、上限値、項目名）は AI の設計
- 関連: [0032](0032-per-plugin-catalog-files.md) / [0033](0033-measurements-feed-portable-and-catalog.md) /
  [0034](0034-patch-catalog-layout.md) / cat-plugin-player `docs/adr/0025-surge-xt-patch-catalog-without-cmrt.md`

## 決定

1. `cmrt export-portable` は config.toml の `cat_music_patterns_dir` を読み、`portable/` を `<checkout>/cmrt-portable/` へ
   丸ごと入れ替えて配置し、`cmrt-portable/index.json`（`portable/` からの `/` 区切りの相対パスを辞書順に並べた目次）を書く。
   項目は `Config` に足さず app が config.toml を直接読む。相対パス・存在しない dir はエラーにする。
   `cmrt build-patch-catalog-cache` も、保存を終えた後に同じ配置をする。項目が無い・空の PC では配置せずに正常終了し、
   配置に失敗したときは catalog を残したままエラーで終える
2. `cmrt_catalog_portable::prepare` は、`cache/catalog.json` が無いときだけ動く。
   local に `portable/` が無ければ目次に従って取得し、`portable/` とこの PC の plugin 一覧から `cc1.json`・`catalog.json` をこの順に書く。
   音色 file の走査も計測もしない。cmrt 以外のアプリは `prepare_with_cmrt_config()` を呼ぶ
   （cmrt の config.toml を読み、無ければ作らずに既定の内容で読む）
   4 アプリが `cmrt-catalog-portable` を直接参照する。統合 catalog の読み込みと画面向けの型は `cmrt-tui-core` に置く
3. plugin 一覧は `cmrt_runtime::catalog_plugin_roots`（載せる/外すの判定は構築と共有し、置き場は roots だけで解決）で得る
4. 行を残すのは「この PC の plugin 一覧で route した plugin key が行の key と一致し、load 計測があり、display が重複しない」行だけ。
   音色 file の有無では絞らない
5. CC1 判定は、この PC の plugin の DLL を 1 回ずつ開いて読んだ版（OB-Xf は構築と同じ `assessed_version`）が
   `portable/` の判定の `plugin_version` と一致するときだけ `cc1.json` に入れる。版を読めない plugin の行は全部判定なし
6. `patch_voicings` は `portable/` の行から組む。`catalog_notes` は外した plugin の案内だけ（drum kit の計測失敗は `portable/` に無いので出さない）
7. 取得に 1 file でも失敗したら再試行せず、`portable/` も統合 catalog も書かずにエラーを返す（次の起動でまた試す）。
   上限は 1 file 300 秒・接続 10 秒・body 512MiB
8. 取得元は既定で `https://raw.githubusercontent.com/cat2151/cat-music-patterns/main/cmrt-portable`。環境変数 `CMRT_PORTABLE_SOURCE`
   に dir か URL を入れると差し替わる。config の `cat_music_patterns_dir` は取得元に使わない
9. 呼ぶ thread: cmrt は `spawn_patch_loader` の別 thread、cat-plugin-player は catalog worker、repl-plugin-player は起動時の `preload` の thread、
   cat-smf-editor は eframe の前に立てる別 thread。cat-smf-editor の drum の catalog は UI thread で同期に読むので、
   作り終える前に開いたら既存の Surge XT 用 catalog を使う。3 アプリは失敗を画面に出さず、stderr か `error.log` に出す
10. 構築は `cache/surge-fx-param-layouts.json`（Surge XT Effects の parameter cache）の写しを `portable/` 直下に入れる。
   `prepare` は `cache/` にそれが無く、この PC の Surge XT Effects の版が file の `plugin_version` と一致するときだけ `cache/` に置く。
   置いたか・置かなかった理由はログ行の `surge_fx_layouts=` に出し、catalog の準備は止めない

## 理由

- 構築の最後に配置するのは、配置を別の手作業にすると、作り直した catalog が cat-music-patterns に入らないまま残り、
  別の PC が古い判定を取得するため。書くのは作業ツリーだけで、commit・push は user がする
- 別の PC で計測しないのが user の要件。`portable/` は計測値を持ち、統合 catalog に足りないのはこの PC の置き場（`plugin_path`・`base`・`dirs`）だけなので、
  置き場の解決だけで組める。作者の PC では変換結果が構築の結果と `patches`（並び順まで）・`plugins`・`patch_voicings`・CC1 の全 record で一致した
- 置き場は roots で足りる。全走査版は Sforzando だけで 17.7 秒かかり、roots は全 profile で約 1ms で `base`・`dirs` が一致した
- 行の選別を route の一致にするのは、`load_from` の検査が「route した key が行の key と違う行」1 つで catalog 全体を失敗させるため
- 版比較を変換でも行うのは、DLL を開く費用が 11 plugin 合計 約 1 秒で、統合 catalog が無いときに別 thread で 1 回走るだけだから。
  Windows の file version は CLAP 19 個のうち 2 個にしか入っておらず使えない
- `cc1.json` を先に書くのは、`catalog.json` の有無を「作り終えた」印に使うため
- git に入れても重くない。`portable/` 49MB は `git gc` 後の pack で 1.65MB、構築の出力は毎回同じで、load 時間の書き換えの差分は数 KB
- raw URL は dir の一覧を返さないので目次が要る。目次は外から来るので `..`・空・`\`・`:` を含む相対パスを弾く
- 取得元を config の項目にしないのは、user が使わないテスト用の設定が生成される config に増えるため。
  `cat_music_patterns_dir` を取得元に使うと、作者の PC では本番 URL からの取得を一度も通らなくなる
- 3 アプリは cmrt の config.toml を作らない。先に作ると、cmrt が後で生成する app 側の設定を欠いた config.toml が残る
- 当初は cat-smf-editor に `cmrt-tui-core` を追加したときの増分ビルドが 39 秒から 43 秒だったため、取得・変換を
  `cmrt-tui-core` に置いた。その後、変換処理を変更すると DAW や Grid Sequencer などの画面テストにも再リンクが
  波及する依存関係を確認し、取得・変換を切り出した。新しい crate から既存の catalog 型を使う依存方向にした
- parameter cache が無いと effect 一覧から Surge XT Effects の preset が消える（作者の PC で 431 件中 291 件）。
  別の PC で作り直さず運ぶのは、生成が GitHub API（未認証は 1 時間 60 回まで）で公式 source を取るため。
  版が違う file を置かないのは、別の release の parameter 対応を当てないため（server も load 時に版を照合して拒む）
- ureq 3 の body の既定上限（10MB）では Dexed の 39MB を読めない。raw.githubusercontent.com の実測 1.5〜4.9 MB/s から 39MB で最大 26 秒程度を見込み、1 file 300 秒にした

## 却下した案

| 案 | 却下理由 |
|---|---|
| 版比較を cmrt の構築時だけにし、変換では `portable/` の判定をそのまま使う | 別の PC の plugin の版が違う判定を載せてしまう。費用は約 1 秒で小さい |
| 変換で `catalog_plugins_detailed`（全走査版）を使う | 音色 file を走査し、Sforzando だけで 17.7 秒かかる |
| 構築時は配置せず、古いことを警告だけする | 手作業が残り、警告を見落とすと同じ漏れになる。配置は数十 MB の file の写しで、構築に比べて軽い |
| 取得の機能を各アプリに持たせる | user の要件（cmrt 側の crate を呼ぶだけ）。形式の追随も cmrt 側だけで済む |
| cat-music-patterns が更新されたら取り直す | local に `portable/` が無いときだけ取得する、が user の指定 |
| Surge XT 用 catalog の fallback を消す | 機能の削除にあたる。取得が失敗したときの保険として残す（user 承認） |
| 生成される config.toml に `cat_music_patterns_dir` を有効な行で出す | その dir が無い PC で毎回エラーの元になる。例はコメントで出す |

## 結果

- 作者の PC で `patch-catalog/` を空にして local の checkout を取得元に起動すると、4 アプリとも 36716 行の統合 catalog を作り、音色が一覧に出る
- 変換後の `cache/` に無いのは `sources.json`・`patch-pitch-tracking*.json` など構築だけが書く file。Surge XT Effects の parameter cache は、
  別の PC の Surge XT Effects の版が構築した PC と違うと置かれず、その PC の effect 一覧に Surge XT Effects が出ない
- 4 アプリの process に plugin の DLL を version 読みのために読み込む。作者の PC では読み込み後も落ちなかった
- cat-music-patterns が更新されても、local に `portable/` がある PC は取り直さない。取り直すには `patch-catalog/` の `portable/` と `cache/catalog.json` を消す
