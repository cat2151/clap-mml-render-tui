//! Niner の音色を 2 パート（kick と clap）に載せ、grid と同じ送り方で
//! 再生 → 停止 → 片方の音色だけ差し替え（hh、sd1）→ 再生 を繰り返して、device へ出た波形を録って調べる。
//!
//! 見ること:
//! - 2 回目以降の kick が 1 回目と同じ波形（もう片方の差し替えが kick の instance の state を上書きしない）
//! - 差し替えた側は回ごとに違う音（差し替えが効いている）
//! - 音符の無い区間と停止中は無音で、立ち上がりは送った音符の数だけ（Niner の内蔵 pattern が
//!   再生の再開で鳴り出さない）
//!
//! 使う音色はどれも Drift 0 なので、同じ state なら打鍵ごとの波形は揺れない。
//!
//! ```text
//! $env:CMRT_TEST_PLAY_SERVER_EXE = "...\clap-mml-realtime-play-server.exe"
//! cargo test -p cmrt-realtime-play -- --ignored niner_parts --nocapture
//! ```
//! Niner（`niner.clap`）が play server の既定の場所に導入されていること。

use std::{
    path::Path,
    time::{Duration, Instant},
};

use crate::{LiveTimelineConfig, TimelineMidiEvent};

use super::harness::{pick_port, TestPlayServer, PLAY_SERVER_EXE_ENV};

const INSTANCE_COUNT: usize = 4;
const KICK: &str = "niner.clap/Clean Sub.niner:";
/// 2 つ目のパートへ回ごとに載せる音色。
const SECOND_PARTS: [&str; 3] = [
    "niner.clap/clap.niner:",
    "niner.clap/hh.niner:",
    "niner.clap/sd1.niner:",
];
/// kick は 0 秒、もう片方は 1.5 秒に 1 打ずつ（kick の余韻が閾値を割ってから）。2.5〜3.5 秒は音符の無い区間。
const SECOND_HIT_SECONDS: f64 = 1.5;
const PASS: Duration = Duration::from_millis(3_500);
const STOPPED: Duration = Duration::from_millis(700);
const CAPTURE_SECONDS: f64 = 16.0;
/// 立ち上がりと無音の境目。auto gain は既定で切ってあるので、生の振幅で比べられる。
const SOUND_THRESHOLD: f32 = 1e-3;
/// 立ち上がりの前にこれだけ無音が続いたら、新しい音の頭とみなす。
const ONSET_GAP_SECONDS: f64 = 0.1;
const COMPARE_SECONDS: f64 = 0.25;

#[test]
#[ignore = "実機の play server 実行ファイルと Niner が要る（CMRT_TEST_PLAY_SERVER_EXE）"]
fn niner_parts_keep_their_own_state_across_stop_switch_and_restart() {
    let exe = std::env::var(PLAY_SERVER_EXE_ENV).unwrap_or_else(|_| {
        panic!("{PLAY_SERVER_EXE_ENV} に play server の実行ファイルを渡すこと")
    });
    let capture_path = std::env::temp_dir().join(format!(
        "cmrt-niner-parts-{}-{}.wav",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_file(&capture_path);
    let port = pick_port(53_000);
    let _server = TestPlayServer::spawn_with_env(
        &exe,
        port,
        INSTANCE_COUNT,
        &[
            (
                "CMRT_OUTPUT_CAPTURE_WAV",
                capture_path.to_string_lossy().into_owned(),
            ),
            ("CMRT_OUTPUT_CAPTURE_SECONDS", CAPTURE_SECONDS.to_string()),
        ],
    );
    let cfg = crate::tests::cfg_for_port(port);
    let supervisor =
        crate::RealtimePlayServerSupervisor::with_live_instance_count(&cfg, INSTANCE_COUNT);
    supervisor
        .ensure_started_for_fast_midi()
        .expect("起動済みサーバーへ繋がらない");

    supervisor.stop_live_all().unwrap();
    supervisor.prepare_live_patch(0, Some(KICK)).unwrap();
    for (pass, second_part) in SECOND_PARTS.iter().enumerate() {
        if pass > 0 {
            std::thread::sleep(STOPPED);
        }
        supervisor.prepare_live_patch(1, Some(second_part)).unwrap();
        play_pass(&supervisor, pass as u64 + 1);
        supervisor.stop_live_all().unwrap();
    }

    let (samples, sample_rate) = wait_for_capture(&capture_path);
    if let Some(dir) = std::env::var_os("CMRT_TEST_WAV_OUT_DIR") {
        let kept = Path::new(&dir).join("niner_parts_capture.wav");
        std::fs::copy(&capture_path, &kept).unwrap();
        eprintln!("niner-parts: capture={}", kept.display());
    }
    let _ = std::fs::remove_file(&capture_path);
    let onsets = onsets(&samples, sample_rate);
    eprintln!(
        "niner-parts: sample_rate={sample_rate} frames={} onsets_s={:?}",
        samples.len(),
        onsets
            .iter()
            .map(|&at| at as f64 / f64::from(sample_rate))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        onsets.len(),
        2 * SECOND_PARTS.len(),
        "立ち上がりは送った打鍵（各回 kick と 2 つ目のパート）の数だけのはず"
    );
    let window = (COMPARE_SECONDS * f64::from(sample_rate)) as usize;
    let segment = |index: usize| &samples[onsets[index]..(onsets[index] + window)];
    for pass in 1..SECOND_PARTS.len() {
        let kick_again = aligned_difference(segment(0), segment(2 * pass));
        eprintln!("niner-parts: pass {pass} kick diff from the 1st={kick_again:.5}");
        assert!(
            kick_again < 0.02,
            "{pass} 回目の kick が最初と違う（もう片方の差し替えで state が変わった？）: {kick_again}"
        );
    }
    for (a, part_a) in SECOND_PARTS.iter().enumerate() {
        for (b, part_b) in SECOND_PARTS.iter().enumerate().skip(a + 1) {
            let switched = aligned_difference(segment(2 * a + 1), segment(2 * b + 1));
            eprintln!("niner-parts: {part_a} vs {part_b} diff={switched:.3}");
            assert!(
                switched > 0.5,
                "差し替えた側の音が変わっていない: {part_a} vs {part_b}"
            );
        }
    }

    // 各回の音符の無い区間（2 つ目のパートの打鍵から 1 秒後〜次の回の頭）と停止中は無音。
    let second = |seconds: f64| (seconds * f64::from(sample_rate)) as usize;
    for pass in 0..SECOND_PARTS.len() {
        let from = (onsets[2 * pass + 1] + second(1.0)).min(samples.len());
        let to = onsets.get(2 * pass + 2).copied().unwrap_or(samples.len());
        let quiet = peak(&samples[from..to]);
        eprintln!("niner-parts: pass {pass} peak without notes={quiet:.6}");
        assert!(
            quiet < SOUND_THRESHOLD,
            "{pass} 回目の音符の無い区間か停止中に音が出た"
        );
    }
}

/// grid と同じく timeline を張り、kick を 0 秒、instance 1 を 1.5 秒に置いて 1 回分流す。
fn play_pass(supervisor: &crate::RealtimePlayServerSupervisor, timeline_id: u64) {
    supervisor
        .begin_live_timeline(LiveTimelineConfig {
            timeline_id,
            sample_rate_hz: 48_000.0,
            tempo_bpm: 120.0,
            time_signature_numerator: 4,
            time_signature_denominator: 4,
        })
        .expect("timeline を張れない");
    let hit = |instance_id: u8, at: f64| {
        [
            TimelineMidiEvent {
                timeline_id,
                instance_id,
                timeline_seconds: at,
                message: [0x90, 36, 127],
            },
            TimelineMidiEvent {
                timeline_id,
                instance_id,
                timeline_seconds: at + 0.1,
                message: [0x80, 36, 0],
            },
        ]
    };
    let events: Vec<TimelineMidiEvent> = hit(0, 0.0)
        .into_iter()
        .chain(hit(1, SECOND_HIT_SECONDS))
        .collect();
    supervisor
        .send_timeline_events(&events)
        .expect("timeline イベントを送れない");
    std::thread::sleep(PASS);
}

/// 録り終えて書き出されるまで待ち、左右の平均（mono）と sample rate を返す。
fn wait_for_capture(path: &Path) -> (Vec<f32>, u32) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(mut reader) = hound::WavReader::open(path) {
            let spec = reader.spec();
            if let Ok(samples) = reader.samples::<f32>().collect::<Result<Vec<_>, _>>() {
                assert_eq!(spec.channels, 2);
                let mono = samples
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|[left, right]| (left + right) * 0.5)
                    .collect();
                return (mono, spec.sample_rate);
            }
        }
        assert!(
            Instant::now() < deadline,
            "capture WAV が書き出されない: {}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// 無音が [`ONSET_GAP_SECONDS`] 以上続いた後に閾値を越えた frame。
fn onsets(samples: &[f32], sample_rate: u32) -> Vec<usize> {
    let gap = (ONSET_GAP_SECONDS * f64::from(sample_rate)) as usize;
    let mut quiet_run = gap;
    let mut found = Vec::new();
    for (index, sample) in samples.iter().enumerate() {
        if sample.abs() >= SOUND_THRESHOLD {
            if quiet_run >= gap {
                found.push(index);
            }
            quiet_run = 0;
        } else {
            quiet_run += 1;
        }
    }
    found
}

/// `b` を ±64 frame ずらした中で最も近い位置での、`a` に対する相対差（RMS 比）。
fn aligned_difference(a: &[f32], b: &[f32]) -> f64 {
    const SHIFT: usize = 64;
    let energy: f64 = a[SHIFT..a.len() - SHIFT]
        .iter()
        .map(|x| f64::from(*x).powi(2))
        .sum();
    (0..=2 * SHIFT)
        .map(|shift| {
            let diff: f64 = a[SHIFT..a.len() - SHIFT]
                .iter()
                .zip(&b[shift..])
                .map(|(x, y)| f64::from(x - y).powi(2))
                .sum();
            (diff / energy).sqrt()
        })
        .fold(f64::INFINITY, f64::min)
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |max, x| max.max(x.abs()))
}
