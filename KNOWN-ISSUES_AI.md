# KNOWN-ISSUES_AI

- `portable/` だけから catalog を作り直すと、CC1 判定に失敗した音色の error 文中のパスが絶対パスでなく置き場からの相対（例: `patches_factory\Basses\Bass 3.fxp: ...`）で出る
- `cmrt render-mml` に音色入りの先頭 JSON 付き MML を渡すと、鳴るのはその音色なのに出力の行は `patch='(無指定)' plugin=Surge XT` と出る
- Vaporizer2 の設定画面で mod wheel（CC1）の割り当てを変えると、catalog を作り直しても CC1 の sweep が止まる音色は前のままで、音程の変わる音色が揺れたり、変わらない音色で sweep が止まったりする
- Surge XT で弦や管を comb filter で鳴らす一部の音色（`Grey And Black`・`Cascade`・`Huangshan` など）は、CC1 の sweep が止まらず、音程が大きく上下する
- grid sequencer の和音の行で、自分で足した Sforzando の `.sfz` や Floe の音色が選ばれると、和音でなく 1 音しか鳴らないことがある（この 2 音源は mono の設定を読まず、全部 poly とみなす）。
- Altitude か Apricot を新しい版へ更新した後、grid sequencer の和音の行で、和音でなく 1 音しか鳴らない音色が選ばれることがある（確かめた版以外では、全音色を poly とみなす）
- 長い build の直後など、音色ファイルをしばらく読んでいないときに catalog を作り直すと、いつもより 20 秒ほど長くかかることがある（mono を読む処理が、最初の 1 回だけ 25 秒、2 回目からは 0.5 秒だった。理由は確かめていない）
- `cargo test` で loop-browser の `typing_a_filter_query_stays_under_the_keystroke_budget` がたまに落ちる（1 打鍵 50 ms の時間の予算を超える。単独で 3 回走らせると通る。ほかの build と重なったときの負荷と見ているが、確かめていない）
- cmrt を一度も起動していない PC では、cat-plugin-player・repl-plugin-player の Chord 欄と audio-plugin-keyboard の `Rnd: chord` に、Surge XT の `Solo Violin` のような 1 音しか鳴らない音色が出る（Surge XT の mono の判定表を取得するのは cmrt だけ。cmrt を 1 回起動すると直る）
