use super::*;
use std::path::PathBuf;

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Self(std::env::temp_dir().join(format!(
            "cmrt_measurement_reuse_{label}_{}_{suffix}",
            std::process::id()
        )))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn load(ms: u64) -> LoadTimes {
    LoadTimes {
        second_load_ms: Some(ms),
        ..LoadTimes::default()
    }
}

fn cc1(version: &str, error: &str) -> Observation {
    Observation::MeasurementFailed {
        routing_unresolved: "r".into(),
        plugin_version: Some(version.into()),
        error: error.into(),
    }
}

fn cc1_error(observation: &Observation) -> &str {
    match observation {
        Observation::MeasurementFailed { error, .. } => error,
        _ => unreachable!(),
    }
}

fn kit(notes: Option<Vec<u8>>) -> DrumKitAssignment {
    DrumKitAssignment {
        drum_kit: true,
        drum_kit_notes: notes,
        ..DrumKitAssignment::default()
    }
}

/// 呼ばれた鍵を種類ごとに控え、決まった値を返す。
#[derive(Default)]
struct Recorder {
    load: Vec<Key>,
    sfz: Vec<Key>,
    drum_kit: Vec<Key>,
    cc1: Vec<Key>,
}

impl Measure for Recorder {
    fn load(&mut self, keys: &[Key], sink: &mut Sink<'_, LoadTimes>) -> Result<()> {
        self.load.extend_from_slice(keys);
        keys.iter().for_each(|key| sink(key.clone(), load(777)));
        Ok(())
    }
    fn sfz(&mut self, keys: &[Key], sink: &mut Sink<'_, Option<SfzWeight>>) -> Result<()> {
        self.sfz.extend_from_slice(keys);
        keys.iter()
            .for_each(|key| sink(key.clone(), Some(SfzWeight { files: 7, bytes: 7 })));
        Ok(())
    }
    fn drum_kit(&mut self, keys: &[Key], sink: &mut Sink<'_, DrumKitAssignment>) -> Result<()> {
        self.drum_kit.extend_from_slice(keys);
        keys.iter()
            .for_each(|key| sink(key.clone(), kit(Some(vec![36]))));
        Ok(())
    }
    fn cc1(&mut self, keys: &[Key], sink: &mut Sink<'_, Observation>) -> Result<()> {
        self.cc1.extend_from_slice(keys);
        keys.iter()
            .for_each(|key| sink(key.clone(), cc1("2.0", "measured")));
        Ok(())
    }
}

fn append<K: Kind>(dir: &Path, key: &Key, value: &K::Value) {
    Appender::<K>::open(dir)
        .unwrap()
        .append(key, value)
        .unwrap();
}

/// 音色は A〜D。①は A、②は B（と A の別の値）を持ち、C・D はどちらにも無い。
/// CC1 は ①に A の旧 version だけ、②に B の今の version がある。
struct Fixture {
    dir: TempDir,
    a: Key,
    b: Key,
    c: Key,
    d: Key,
}

const VERSION: &str = "2.0";

impl Fixture {
    fn new(label: &str) -> Self {
        let dir = TempDir::new(label);
        let [a, b, c, d] = ["A.sfz", "B.sfz", "C.fxp", "D.fxp"].map(|name| Key::new("p", name));
        append::<Load>(&dir.0, &a, &load(1));
        append::<Sfz>(&dir.0, &a, &Some(SfzWeight { files: 1, bytes: 1 }));
        append::<DrumKit>(&dir.0, &a, &kit(Some(vec![1])));
        append::<Cc1>(&dir.0, &self::cc1_key(&a, "1.0"), &cc1("1.0", "old"));
        Self { dir, a, b, c, d }
    }

    fn portable(&self) -> Portable {
        let mut portable = Portable::default();
        portable.load.insert(self.a.clone(), load(100));
        portable.load.insert(self.b.clone(), load(2));
        // error で終わった load は取り込まない。
        portable.load.insert(
            self.c.clone(),
            LoadTimes {
                second_load_error: Some("e".into()),
                ..LoadTimes::default()
            },
        );
        portable
            .sfz
            .insert(self.b.clone(), Some(SfzWeight { files: 2, bytes: 2 }));
        portable.drum_kit.insert(self.b.clone(), kit(Some(vec![2])));
        portable
            .cc1
            .insert(cc1_key(&self.b, VERSION), cc1(VERSION, "portable"));
        portable
    }

    fn wanted(&self) -> Wanted {
        let all = [&self.a, &self.b, &self.c, &self.d]
            .map(Key::clone)
            .to_vec();
        Wanted {
            load: all.clone(),
            sfz: vec![self.a.clone(), self.b.clone()],
            drum_kit: vec![self.a.clone(), self.b.clone()],
            cc1: all.iter().map(|key| cc1_key(key, VERSION)).collect(),
        }
    }
}

fn cc1_key(key: &Key, version: &str) -> Key {
    Key::with_plugin_version(&key.plugin_id, &key.display, version)
}

#[test]
fn only_rows_missing_from_both_the_store_and_portable_are_measured() {
    let fixture = Fixture::new("missing");
    let mut recorder = Recorder::default();

    let measured = run(
        &fixture.dir.0,
        fixture.portable(),
        &fixture.wanted(),
        &[],
        &mut recorder,
    )
    .unwrap();

    let (a, b, c, d) = (&fixture.a, &fixture.b, &fixture.c, &fixture.d);
    assert_eq!(recorder.load, vec![c.clone(), d.clone()]);
    assert!(recorder.sfz.is_empty());
    assert!(recorder.drum_kit.is_empty());
    // A は旧 version の判定しか無いので測る。B は②の今の version の判定を使う。
    assert_eq!(
        recorder.cc1,
        vec![
            cc1_key(a, VERSION),
            cc1_key(c, VERSION),
            cc1_key(d, VERSION)
        ]
    );
    // ①と②の両方にある A は①の値。
    assert_eq!(measured.load.values[a], load(1));
    assert_eq!(measured.load.values[b], load(2));
    assert_eq!(measured.load.values[c], load(777));
    assert_eq!(
        (
            measured.load.from_store,
            measured.load.imported,
            measured.load.measured
        ),
        (1, 1, 2)
    );
    assert_eq!(
        cc1_error(&measured.cc1.values[&cc1_key(b, VERSION)]),
        "portable"
    );
    assert_eq!(measured.cc1.values.len(), 4);

    // 取り込んだ行と測った行は①に残り、次は何も測らない。
    let mut again = Recorder::default();
    let measured = run(
        &fixture.dir.0,
        Portable::default(),
        &fixture.wanted(),
        &[],
        &mut again,
    )
    .unwrap();
    assert!(again.load.is_empty() && again.cc1.is_empty());
    assert_eq!(measured.load.from_store, 4);
    assert_eq!(measured.cc1.from_store, 4);
    assert_eq!(measured.load.values[b], load(2));
}

#[test]
fn values_that_are_not_reusable_are_measured_again() {
    let fixture = Fixture::new("reusable");
    append::<Load>(
        &fixture.dir.0,
        &fixture.b,
        &LoadTimes {
            second_load_error: Some("busy".into()),
            ..LoadTimes::default()
        },
    );
    append::<DrumKit>(&fixture.dir.0, &fixture.a, &kit(None));
    let mut recorder = Recorder::default();

    let measured = run(
        &fixture.dir.0,
        Portable::default(),
        &fixture.wanted(),
        &[],
        &mut recorder,
    )
    .unwrap();

    assert_eq!(
        recorder.load,
        vec![fixture.b.clone(), fixture.c.clone(), fixture.d.clone()]
    );
    assert_eq!(
        recorder.drum_kit,
        vec![fixture.a.clone(), fixture.b.clone()]
    );
    assert_eq!(measured.drum_kit.values[&fixture.a], kit(Some(vec![36])));
}

#[test]
fn remeasure_cc1_measures_every_cc1_row_and_no_other_kind() {
    let fixture = Fixture::new("remeasure");
    // 全行・全種類が①にも②にもある状態にしておく。
    run(
        &fixture.dir.0,
        fixture.portable(),
        &fixture.wanted(),
        &[],
        &mut Recorder::default(),
    )
    .unwrap();
    let mut recorder = Recorder::default();

    let measured = run(
        &fixture.dir.0,
        fixture.portable(),
        &fixture.wanted(),
        &[MeasurementKind::Cc1],
        &mut recorder,
    )
    .unwrap();

    assert!(recorder.load.is_empty());
    assert!(recorder.sfz.is_empty());
    assert!(recorder.drum_kit.is_empty());
    assert_eq!(recorder.cc1, fixture.wanted().cc1);
    assert_eq!(
        (
            measured.cc1.from_store,
            measured.cc1.imported,
            measured.cc1.measured
        ),
        (0, 0, 4)
    );
    // 消してから測ったので、①の cc1 は今回測った行だけ。
    let stored = measurement_store::read::<Cc1>(&fixture.dir.0);
    assert_eq!(stored.len(), 4);
    assert!(stored.values().all(|value| cc1_error(value) == "measured"));
}
