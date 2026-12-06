use super::*;

/// 実機の catalog・cc1.json・effect 置き場から、計測し直さずに `portable/` を一時 dir へ書いて数える。
#[test]
#[ignore = "real catalog cache is required: set CMRT_TEST_CATALOG_CACHE"]
fn installed_catalog_splits_into_files_without_loss() {
    let source = PathBuf::from(std::env::var_os("CMRT_TEST_CATALOG_CACHE").unwrap());
    let catalog: CacheFile = serde_json::from_slice(&fs::read(&source).unwrap()).unwrap();
    let cc1 = Cc1Cache::load_next_to(&source).unwrap().unwrap();
    let effects = AudioEffectCatalog::scan(cmrt_core::builtin_effect_plugins());
    let temp = TempDir::new("installed");

    write(&temp.portable(), &catalog, &cc1, &effects, None).unwrap();

    let mut patch_rows = 0;
    let mut without_cc1 = 0;
    for relative in files_under(&temp.portable()) {
        let file = read(&temp.portable().join(&relative));
        let field = if file.get("patches").is_some() {
            "patches"
        } else {
            "presets"
        };
        let rows = file[field].as_array().unwrap();
        if field == "patches" {
            patch_rows += rows.len();
            without_cc1 += rows.iter().filter(|row| row["cc1"].is_null()).count();
        }
        println!("{:>6} {relative}", rows.len());
    }
    println!(
        "patch rows {patch_rows} / catalog rows {}",
        catalog.patches.len()
    );
    println!("rows without cc1 {without_cc1}");
    assert_eq!(patch_rows, catalog.patches.len());
    let machine_paths: BTreeSet<String> = catalog
        .plugins
        .iter()
        .flat_map(|plugin| std::iter::once(&plugin.plugin_path).chain(&plugin.dirs))
        .chain(effects.plugins().iter().map(|plugin| &plugin.plugin_path))
        .map(|path| {
            serde_json::to_string(path)
                .unwrap()
                .trim_matches('"')
                .to_string()
        })
        .collect();
    // 計測を書き換えないので、ドライブ名らしい文字列は数えて見せるだけにする（音色名に含まれ得る）。
    let mut drive_like = 0;
    for relative in files_under(&temp.portable()) {
        let text = fs::read_to_string(temp.portable().join(&relative)).unwrap();
        for (line_number, line) in text.lines().enumerate() {
            let bytes = line.as_bytes();
            let hit = bytes.windows(3).any(|w| {
                w[0].is_ascii_alphabetic() && w[1] == b':' && (w[2] == b'\\' || w[2] == b'/')
            });
            if hit {
                drive_like += 1;
                println!(
                    "drive-like: {relative}:{}: {}",
                    line_number + 1,
                    line.trim()
                );
            }
        }
        for path in &machine_paths {
            assert!(!text.contains(path.as_str()), "{relative} に {path}");
        }
    }
    println!("drive-like lines {drive_like}");
}
