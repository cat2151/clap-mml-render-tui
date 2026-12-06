# KNOWN-ISSUES_AI

- Sforzando の sfz 置き場に `.sf2`（SoundFont）だけを置いた音源（例: zanderjaz の Mellotron Flute）は、音色一覧に出ず鳴らせない。Sforzando は `.sf2` を GUI へ drop して `.sfz` へ変換したときだけ鳴らし、server の state load では無音になる
- `portable/` だけから catalog を作り直すと、CC1 判定に失敗した音色の error 文中のパスが絶対パスでなく置き場からの相対（例: `patches_factory\Basses\Bass 3.fxp: ...`）で出る
