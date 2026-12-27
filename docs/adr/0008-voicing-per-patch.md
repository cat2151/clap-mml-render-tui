# ADR 0008: voicing は patch ごとに引く / 未知プラグインは poly とみなす

- 状態: 採用
- 決定者: user（TyrellN6・OB-Xf・Altitude・Apricot・Zebralette3 の単音の音色を mono と判定し、和音の行で選ばないこと）。
  duo を mono に数えないことは AI の提案で、user が承認した。確かめていない版の扱いは AI の設計
- 関連: [0007](0007-patch-role-defaults-three-layers.md) /
  [0037](0037-known-mono-chord-patches-are-lead.md)（単音と分かっている chord の音色を lead へ移す） /
  play-server `docs/adr/0005-dexed-mono-mode-is-poly.md` /
  play-server `docs/adr/0014-vvp-as-clap-state.md` /
  play-server `docs/adr/0016-audio-plugin-catalog-api.md`

## 決定

`VoicingPolicy`（`app/src/tui/voicing.rs`）は Config 全体に 1 つではなく、
**`VoicingPolicies` として patch ごとに引き分ける。**

| 値 | 対象 | 振る舞い |
|---|---|---|
| `Sources` | Surge XT | shared JSON / ユーザー判定 / override の 3 層で引く。未判定は `None` |
| `CatalogMetadata` | 音色から mono / poly を読めるプラグイン | catalog 構築時に play-server が読んだ値を使う。読めなければ `None` |
| `AssumePoly` | それ以外 | **全 patch を poly とみなす** |

どのプラグインがどれに当たるかは play-server の `plugin_voicing_source` が決め、この repo にプラグイン名の分岐は無い。

## `CatalogMetadata`: 答えが音色の中にある場合

note dialect が MIDI だけのプラグインは `NOTE_END` が返らないので、`Sources` の probe が
成立しない（play-server 側 ADR 0001）。代わりに音色の中の設定を読む。読む処理は play-server の
`core-lib/src/audio_plugin/voicing.rs` から辿れる。

**mono は「和音を押さえても 1 音しか鳴らない」音色だけ。** 同時に 2 音まで鳴る duo は poly に数える。

| プラグイン | 読む物 |
|---|---|
| Vaporizer2・Six Sines | 音色ファイルの発音モード |
| TyrellN6・Zebralette3 | `.h2p` の `VCC` の `Mode`。duo（3）は poly |
| Altitude・Apricot | state の `Master Mono`。最大 voice 数は見ない（mono なら効かない） |
| OB-Xf | `Polyphony` と、unison が 1 音に使う voice 数。1 音で全 voice を使い切る音色も mono |
| JC303 | 読まずに mono。音色に設定が無く、いつも 1 音 |

- **`VoicingCache`（ユーザー判定 / `voicing_cache.json`）へは流し込まない。**
  そこはユーザーの判定が残る層で、流し込むと音色を差し替えたときに古い判定が残る
- 値は catalog に載せ、起動時は一覧を公開する**前に** memo へ戻す。公開してから戻すと
  「その隙に wheel を回したときだけ、そのプラグインの音色が和音行から消える」状態ができる
- Altitude・Apricot の factory 音色は本体に内蔵で、読むには instance が要る。1 音色ごとに作ると
  Altitude だけで 10 秒を超えるので、1 つの instance で全音色を読み、プロセスにつき 1 回で済ませる
- 確かめていない版の Altitude・Apricot は、全音色を poly とみなす。`None` にすると、プラグインを更新しただけで
  和音行から全部消える

音色を読む方針は**音のほうからも裏取りできる**。`cmrt render-mml --poly-check` が和音と単音 3 本を
レンダリングし RMS の比（`energy_gain`）で mono / poly を判定する（[0011](0011-verification-and-baselines.md)）。
**波形の一致では判定できない**（mono でもノート優先やエンベロープ再トリガで単音と一致せず、
poly のグラニュラ系は同じ MML でも毎回違う波形を出す）。

## なぜ `AssumePoly` を「判定不能」にしなかったか

`matches_role` は `PatchRole::Chord` で `is_poly` を要求し、**未判定は外れ扱い**になる。
`None` を返すと**和音行の候補が必ず 0 件になり、画面ごと使えなくなる**。

poly と外した場合の実害（和音行で単音の音色が鳴る）のほうが軽いので poly 側へ倒した。
Dexed については実測（play-server 側 ADR）により「外した推測」ではない。
Sforzando・Niner・Floe には mono の音色があるが、どれも和音行に入る分類ではないので読まない。

## Surge 専用リソースは他プラグインで取りに行かない

`voicing_shared_source` / `voicing_override_source` は `SourceSet::from_config()` が
`!cfg.is_surge_xt()` で `None` を返すので**ダウンロードもキャッシュ読みも発生しない**。

混在後は判定が「既定プラグインが Surge か」→「**カタログに Surge が載るか**」へ変わった。
`cmrt build-voicing-cache` は probe できない音色（cartridge）を対象から外す。

## 罠

- **`AssumePoly` は「判定していない」ではなく「poly と決めた」。**
  keyboard のステータス行も `detect: poly`（Cached）になる。
  Dexed では実測どおりだが、**未知のプラグインでは推測である**。手動で足した Sforzando や Floe の音色が
  mono でも、和音行へ出る
- **`CatalogMetadata` は読めなければ `None`（未判定）にする。poly へ倒さない。**
  poly へ倒すと Mono の音色が和音行へ出て「最後の 1 音しか鳴らない」になる。
  chord 行の候補が 0 件になる `AssumePoly` 側の事情（上の節）とは逆で、
  ここは**他のプラグインの候補が残るので 0 件にはならない**
- **`--poly-check` の音量比だけでは決まらない音色がある。** duo は mono に見え、mono でも比が閾値の間に入る物がある。
  内蔵 sequencer が host の transport で鳴る音源は、押さえた音符に関わらず mono に見える
- MIDI dialect には `note_id` が無いので `NoteEnd` が返らない。voicing probe は dialect が
  CLAP を含まない場合は**実行しない**（詳細は play-server 側 ADR）

## 壊れたら気づく場所

| テスト | 落ちたら |
|---|---|
| play-server `plugin-presets/src/vaporizer2/tests.rs::only_mono_reads_as_not_poly` | 判定が綴りの一覧になっている（新しい Poly 値で壊れる） |
| play-server `core-lib/src/audio_plugin/voicing/tests.rs` | 読めない音色を poly とみなしている、`.h2p` を別の製品として読んでいる |
| play-server `core-lib/src/render/tests/mono_patches.rs`（ignored、実 plugin） | factory 音色の mono の件数が変わった |
| `app/src/tui/voicing/tests.rs::a_three_plugin_catalog_reads_each_patch_form_its_own_way` | 3 方針の引き分けが壊れた |
| `app/src/tui/patch_role_report/tests/installed_chord_rows.rs`（ignored、実 catalog） | mono の音色が chord role か和音行の候補に残る |
