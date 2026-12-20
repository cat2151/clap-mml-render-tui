# ADR 0036: CC1 で音程が変わるかは接続から決め、接続を読めない音色だけ音で比べる

- 状態: 採用
- 決定者: user（Altitude・TyrellN6・Zebralette3・Apricot・Vaporizer2・Six Sines・Surge XT の接続を実際に読むこと）。
  接続を読む処理を play-server に音源ごとに 1 つだけ置くこと、揺れの速さや深さを変える接続も「音程が変わる」に数えること、
  確かめた版以外を音の比較に戻すことは AI の提案で、user が承認した。下の「分類」の細則は AI の設計。
  接続を先に見て、分からなければ音で比べるという順序は既存の作りで、決定者の記録は無い
- 関連: [0013](0013-server-owned-audio-plugin-abstraction.md) / [0033](0033-measurements-feed-portable-and-catalog.md)（判定の使い回し） /
  cat-plugin-player の ADR 0038・0039（同じ読み方をする Macro）

## 決定

1. catalog 構築は、音色ごとに次の順で CC1 を調べる
   1. 接続を読む（`app/src/patch_catalog_cache/cc1/routing.rs` の `Inspector`）。読めたら、それで決める
   2. 読めない音色だけ、CC1 = 0 と 127 で鳴らして音程の動きを比べる（同 `cc1/audio.rs`・`cc1/pitch.rs`）
2. 「読めない」は推測で埋めない。形を確かめていない版、未知の形の state、分類できない接続先は、どれも読めない扱いにして 2 へ回す
3. 「音程が変わる」に数えるのは、接続なら `vibrato` と `fixed_pitch_change`、音なら 3 つの `..._candidate` だけ。
   `pitch_uncertain` と計測の失敗は「変わる」に数えない
4. 音色の中の接続を読む処理は play-server が持ち、どの音源も同じ型（`Cc1Reach`）を返す。この repo は版を比べ、結果を分類名に写す。
   Surge XT と Dexed だけは、state の解釈もこの repo にある

## 分類

CC1 から Matrix・Math・Macro を通り抜けてたどり着く項目で決める。

- `fixed_pitch_change`: 音程の項目に届く
- `vibrato`: LFO・Envelope などの変調の項目か、割り当ての深さに届き、その変調の行き先をたどると音程に着く。
  深さを動かす接続は、その割り当ての行き先だけを見る。速さなどは、その変調の行き先を全部見る
- `non_pitch_routing`: ほかの項目にだけ届く
- `unconnected`: どこにも届かない

深さが 0 の割り当ては接続に数えない。ただし TyrellN6・Zebralette3 では、別の変調がその深さを動かすなら数える。
Vaporizer2 は、保存値が 0 の行の変調元を本体が読まないので、深さを動かす行があっても数えない。

「音程の項目」は音源ごとに決める。Detune のように、同じ名前でも基音が動くかどうかが音源で違う物がある。

| 音源 | 音程に数える | 音程に数えない |
|---|---|---|
| Altitude・Apricot | 名前に `Pitch` を含む parameter。Apricot は `Master Octave` も | Unison Detune（voice が 1 つなら動かない） |
| TyrellN6・Zebralette3 | osc の音程、Detune（voice が 1 つでも動く）、TyrellN6 の osc2 への FM | SoftSync、Spectral Distortion、Glide の速さ |
| Vaporizer2 | osc の音程 | `Osc*Detune`（平均の音程を保って voice を広げる） |
| Six Sines | 全体と Op の音程・周波数比。ほかの Op を変調するだけの Op の比も含む | Extended waveform、位相 |
| Surge XT | scene と osc の音程、FM3 の変調側の比と周波数、Frequency Shifter の Left・Right。Rotary Speaker の揺れと Osc Drift は `vibrato` | Sync、formant、Unison Detune、FM の深さ、glide の速さ、delay・chorus |

接続を読んでも音の比較へ回す物:

- Vaporizer2 は、本体の設定（マシンごと）で CC1 の割り当てが出荷時と違うとき、全音色
- Six Sines は、CC1 が FM の深さへつながる音色
- Surge XT は、Formula・埋め込みの MIDI controller map がある音色、種類ごとの意味を確かめていない osc と effect へ届く音色、
  comb filter の cutoff へ LFO か envelope を通って届く音色。comb filter へ直接届く音色は `non_pitch_routing` とする

## 理由

- 音の比較は誤りが多い。Altitude の factory 449 音色で「変わる」とした 4 音色のうち 3 つは filter の cutoff だけにつながり、
  接続では音程に届く 5 音色のうち 4 つを見逃した。鳴らすたびに音が変わる音色が多いことも、比較を難しくする
- cat-plugin-player と grid sequencer は「音程が変わる」音色で CC1 を 0 に固定する。誤検出は要らない所で CC1 を止め、見逃しは音程を揺らす
- 揺れの速さや深さだけを変える接続も、CC1 を動かせば音程の揺れ方が変わる。音程への直接の接続だけを見ると、上の 5 音色は 1 つも拾えない
- 音色の中には plugin の版が入っていないことが多く、形の検査だけでは番号のずれた版を見分けられない。版は plugin から読んで比べる
- 同じ音色を Macro 欄と mono の判定も読む。読む処理を repo ごとに書くと、版が上がったときに片方だけ直る

## 却下した案

| 案 | 却下理由 |
|---|---|
| 全音源を音の比較だけで決める | 上の誤りが残る。Dexed の約 3 万音色も全部鳴らすことになる |
| Altitude の Matrix だけを読む | CC1 がつながる 332 音色のうち 299 は Math だけを通るので、ほとんどを「接続なし」と誤る |
| Vaporizer2 の matrix の `ModWheel` だけを読む | 本体の出荷時の設定で CC1 が `Custom modulator 1` も動かす。`ModWheel` を使う音色は 2 つだけで、ほとんどを「接続なし」と誤る |
| 確かめていない版も同じ位置で読む | state の位置や番号が変わっていても気づけず、根拠のある判定に見える |
| Surge XT の comb filter を全部音程に数える | 直接届く 5 音色を鳴らすと、3 つは 1300 cent 以上、2 つは 6 cent 以下で、cutoff だけでは分けられない |
| `pitch_uncertain` も「変わる」に数える | 音を比べる音源では数割がこれになり、音程の変わらない音色でも CC1 が止まる |

## 罠

- 読む処理を足しても、保存済みの判定は plugin の版が同じなら使い回される（[0033](0033-measurements-feed-portable-and-catalog.md)）。
  足した音源の行を計測データと `portable/` の両方から除かないと、古い判定のまま残る
- 短い envelope の音色は、鳴り出しだけ音程が動く。鳴り始めを外して測ると「動かない」に見える（Apricot の `LD Constant`）
- cutoff や音量で倍音の強さが入れ替わると、音の比較は octave 単位で動いたと誤る。CC1 = 0 どうしの対照を必ず取る

## 結果

- 読む処理の無い音源（Niner・Floe）でも構築は成功する。進捗に「接続判定を準備できません」と出るだけで、判定の精度が低いことは完了時に分からない
- 接続があるかだけを見て、変化が耳に届く大きさかは見ない。深さがごく小さい接続や、音量 0 の osc への接続も数える
- envelope や LFO を鳴らし直す設定は追わない
- Vaporizer2 の判定は構築時の本体の設定に依る。設定を後で変えても、判定は作り直されない
- Altitude・Apricot は factory 音色で確かめた長さの state だけを読む。それと違う user 音色は音の比較へ回る
- 音源ごとにどの読み方を使うかの分岐は、この repo の `Inspector` にある。[0013](0013-server-owned-audio-plugin-abstraction.md) の
  「TUI 側に plugin 名の分岐を足さない」の例外で、構築だけが通る

## 番人テスト

- `app/src/patch_catalog_cache/cc1/routing/` の各 `tests.rs`: 4 分類への対応、読めない音色と確かめていない版がエラーになる
  （＝音の比較へ回る）こと。Surge XT はたどり方と parameter 名の分け方も
- play-server の `plugin-presets/src/` の `nakst`・`u_he/h2p`・`vaporizer2/cc1`・`six_sines` の `tests.rs`: 合成した音色でのたどり方
- play-server の `core-lib/src/render/tests/` の `altitude/routing.rs`・`apricot/routing.rs`・`h2p_cc1.rs`・`cc1_routing.rs`
  （ignored、実 plugin）: factory 音色の分類ごとの件数と、代表の音色を CC1 = 0 と 127 で鳴らした音程が分類と合うこと（Altitude は件数だけ）
