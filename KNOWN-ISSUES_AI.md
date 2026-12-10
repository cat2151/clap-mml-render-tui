# KNOWN-ISSUES_AI

- `portable/` だけから catalog を作り直すと、CC1 判定に失敗した音色の error 文中のパスが絶対パスでなく置き場からの相対（例: `patches_factory\Basses\Bass 3.fxp: ...`）で出る
- `cmrt render-mml` に音色入りの先頭 JSON 付き MML を渡すと、鳴るのはその音色なのに出力の行は `patch='(無指定)' plugin=Surge XT` と出る
