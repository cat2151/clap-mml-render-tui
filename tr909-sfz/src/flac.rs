use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::thread;

use anyhow::{anyhow, bail, Context, Result};
use flacenc::{bitsink::ByteSink, component::BitRepr, config::Encoder, error::Verify};

pub(super) const SAMPLES_DIR: &str = "Samples";

pub(super) fn convert(input: &Path, destination: &Path, samples: &BTreeSet<&Path>) -> Result<()> {
    let samples: Vec<_> = samples.iter().copied().collect();
    let config = Encoder::default()
        .into_verified()
        .map_err(|error| anyhow!("FLAC エンコーダーの設定が無効です: {error:?}"))?;
    let workers = thread::available_parallelism().map_or(1, |count| count.get().min(4));
    let batch_size = samples.len().div_ceil(workers).max(1);
    thread::scope(|scope| {
        let config = &config;
        let jobs: Vec<_> = samples
            .chunks(batch_size)
            .map(|batch| {
                scope.spawn(move || -> Result<()> {
                    for sample in batch {
                        let wav = input.join(sample);
                        let flac = destination.join(sample).with_extension("flac");
                        encode(config, &wav, &flac)
                            .with_context(|| format!("FLAC に変換できません: {}", wav.display()))?;
                    }
                    Ok(())
                })
            })
            .collect();
        jobs.into_iter().try_for_each(|job| {
            job.join()
                .map_err(|_| anyhow!("FLAC の変換スレッドが異常終了しました"))?
        })
    })
}

fn encode(config: &flacenc::error::Verified<Encoder>, wav: &Path, flac: &Path) -> Result<()> {
    let mut reader = hound::WavReader::open(wav)?;
    let spec = reader.spec();
    if spec.sample_format != hound::SampleFormat::Int || !matches!(spec.bits_per_sample, 16 | 24) {
        bail!("16-bit または 24-bit PCM の WAV が必要です");
    }
    let samples = reader.samples::<i32>().collect::<Result<Vec<_>, _>>()?;
    let source = flacenc::source::MemSource::from_samples(
        &samples,
        usize::from(spec.channels),
        usize::from(spec.bits_per_sample),
        spec.sample_rate as usize,
    );
    let stream = flacenc::encode_with_fixed_block_size(config, source, config.block_size)
        .map_err(|error| anyhow!("{error}"))?;
    let mut sink = ByteSink::new();
    stream.write(&mut sink)?;
    fs::create_dir_all(flac.parent().context("FLAC の出力先が不明です")?)?;
    fs::write(flac, sink.as_slice())?;
    Ok(())
}
