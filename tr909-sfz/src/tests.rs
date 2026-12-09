use std::collections::BTreeSet;
use std::io::{Cursor, Write};
use std::path::Path;

use super::{fs, generate, kit, sfz, ARCHIVE_NAME, KIT_NAME, SFZ_NAME};

const ORIGINAL_README: &[u8] = b"Original sample pack\r\n5\x81\x7e5\r\n";

fn write_archive(root: &Path, wav: &[u8], skip: Option<&str>) {
    let samples: BTreeSet<_> = kit::groups()
        .into_iter()
        .flat_map(|group| group.layers.into_iter().map(|layer| layer.sample))
        .collect();
    let mut writer = zip::ZipWriter::new(fs::File::create(root.join(ARCHIVE_NAME)).unwrap());
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for sample in samples {
        let sample = sample
            .to_str()
            .unwrap()
            .replace(std::path::MAIN_SEPARATOR, "/");
        if Some(sample.as_str()) == skip {
            continue;
        }
        writer
            .start_file(format!("TR-909-96kHz-24bit/{sample}"), options)
            .unwrap();
        writer.write_all(wav).unwrap();
    }
    if skip != Some("Readme.txt") {
        writer
            .start_file("TR-909-96kHz-24bit/Readme.txt", options)
            .unwrap();
        writer.write_all(ORIGINAL_README).unwrap();
    }
    writer
        .start_file("__MACOSX/TR-909-96kHz-24bit/._Readme.txt", options)
        .unwrap();
    writer.write_all(b"metadata").unwrap();
    writer.start_file("../unrelated.txt", options).unwrap();
    writer.write_all(b"unrelated").unwrap();
    writer.finish().unwrap();
}

#[test]
fn renders_one_kit_with_complete_velocity_layers() {
    let sfz = sfz::render(&kit::groups()).unwrap();
    assert!(sfz.contains("<control>\nhint_ram_based=1\n"));
    assert!(sfz.contains("label_key38=Snare\n"));
    assert!(!sfz.contains(" sw_"));
    assert!(sfz.contains("<global> loop_mode=one_shot amp_veltrack=0"));
    assert!(sfz.contains("<group> key=42 group=1\n"));
    assert!(sfz.contains("<group> key=42 amp_veltrack=100 group=1\n"));
    assert!(sfz.contains("<group> key=46 group=2 off_by=1 off_mode=fast\n"));
    let groups: Vec<_> = sfz.split("<group>").skip(1).collect();
    assert_eq!(groups.len(), 29);
    assert!(sfz.contains("label_cc21=Flam Interval\nset_cc21=0\n"));
    for (key, prefix, suffix) in [
        (52, "BassDrum909-Flam", "-Tune100-Attack100-Decay100.flac"),
        (53, "Snare909-flam", "-Tune050-Tone100-Decay100.flac"),
        (54, "LowTom-flam", "-Tune050-Decay100.flac"),
        (55, "MidTom-flam", "-Tune050-Decay100.flac"),
        (56, "HiTom-flam", "-Tune050-Decay100.flac"),
    ] {
        let flam = groups
            .iter()
            .find(|group| group.starts_with(&format!(" key={key}\n")))
            .unwrap();
        let regions: Vec<_> = flam
            .lines()
            .filter(|line| line.starts_with("<region>"))
            .collect();
        assert_eq!(regions.len(), 8);
        for (index, region) in regions.into_iter().enumerate() {
            let low = index * 16;
            let high = low + 15;
            assert!(region.starts_with(&format!(
                "<region> lovel=1 hivel=127 locc21={low} hicc21={high} sample="
            )));
            assert!(region.ends_with(&format!("{prefix}{}{suffix}", index + 1)));
        }
    }
    for (key, label, stem, count) in [
        (57, "Snare + Clap", "Snare909-and-Clap909-shot", 8),
        (58, "Rim Shot (Shot)", "RimShot909-shot", 10),
        (59, "Hand Clap (Shot)", "HandClap909-shot", 8),
    ] {
        assert!(sfz.contains(&format!("label_key{key}={label}\n")));
        let header = format!(" key={key} seq_length={count}\n");
        let group = groups
            .iter()
            .find(|group| group.starts_with(&header))
            .unwrap();
        assert_eq!(group.matches("<region>").count(), count);
        for (index, region) in group
            .lines()
            .skip(1)
            .filter(|line| !line.is_empty())
            .enumerate()
        {
            let sequence = index + 1;
            assert!(region.starts_with(&format!(
                "<region> lovel=1 hivel=127 seq_position={sequence} sample="
            )));
            assert!(region.ends_with(&format!("{stem}{sequence}.flac")));
        }
    }
    assert!(sfz.contains("label_cc20=Shuffle Mode\nset_cc20=0\n"));
    let rim_shuffle = groups
        .iter()
        .find(|group| group.starts_with(" key=60\n"))
        .unwrap();
    assert_eq!(rim_shuffle.matches("<region>").count(), 7);
    let cc_bounds = [
        (0, 17),
        (18, 35),
        (36, 53),
        (54, 72),
        (73, 90),
        (91, 108),
        (109, 127),
    ];
    for (index, (low, high)) in cc_bounds.into_iter().enumerate() {
        let region = rim_shuffle.lines().nth(index + 1).unwrap();
        assert!(region.starts_with(&format!(
            "<region> lovel=1 hivel=127 locc20={low} hicc20={high} sample="
        )));
        assert!(region.ends_with(&format!("RimShot909-shuffle{}-112BPM.flac", index + 1)));
    }
    let hat_shuffle = groups
        .iter()
        .find(|group| group.starts_with(" key=61 group=2 off_by=1 off_mode=fast\n"))
        .unwrap();
    let mut regions = hat_shuffle
        .lines()
        .filter(|line| line.starts_with("<region>"));
    for (index, (low, high)) in cc_bounds.into_iter().enumerate() {
        for (decay_low, decay_high, decay) in [(0, 63, "000"), (64, 127, "100")] {
            let region = regions.next().unwrap();
            assert!(region.starts_with(&format!(
                "<region> lovel=1 hivel=127 locc20={low} hicc20={high} locc104={decay_low} hicc104={decay_high} sample="
            )));
            assert!(region.ends_with(&format!(
                "OpenHat-Dec100-cut-ClosedHat-Dec{decay}-Shuffle{}.flac",
                index + 1
            )));
        }
    }
    assert_eq!(regions.next(), None);
}

#[test]
fn accent_layers_cover_every_velocity_in_the_default_knob_step() {
    let sfz = sfz::render(&kit::groups()).unwrap();
    for (key, suffix, cc_ranges) in [
        (
            36,
            "",
            " locc22=102 hicc22=127 locc23=102 hicc23=127 locc24=102 hicc24=127",
        ),
        (37, "", ""),
        (
            38,
            "",
            " locc25=51 hicc25=75 locc26=102 hicc26=127 locc27=102 hicc27=127",
        ),
        (39, "", ""),
        (41, "", " locc28=58 hicc28=68 locc29=116 hicc29=127"),
        (42, " group=1", " locc104=102 hicc104=127"),
        (45, "", " locc30=58 hicc30=68 locc31=116 hicc31=127"),
        (46, " group=2 off_by=1 off_mode=fast", ""),
        (49, "", " locc105=58 hicc105=68"),
        (50, "", " locc102=58 hicc102=68 locc103=116 hicc103=127"),
        (51, "", " locc106=58 hicc106=68"),
    ] {
        let header = format!(" key={key}{suffix}\n");
        let group = sfz
            .split("<group>")
            .find_map(|group| group.strip_prefix(&header))
            .unwrap();
        let mut next_velocity = 1;
        let mut count = 0;
        for (index, line) in group
            .lines()
            .filter(|line| line.starts_with("<region>"))
            .enumerate()
        {
            let (conditions, path) = line.split_once(" sample=").unwrap();
            let (low, high_and_ccs) = conditions
                .strip_prefix("<region> lovel=")
                .unwrap()
                .split_once(" hivel=")
                .unwrap();
            let high = high_and_ccs
                .strip_suffix(cc_ranges)
                .unwrap()
                .parse::<u8>()
                .unwrap();
            assert_eq!(low.parse::<u8>().unwrap(), next_velocity);
            assert!(high >= next_velocity);
            assert!(path.contains(&format!("-accent{:03}", index * 10)));
            if index == 10 {
                assert_eq!((next_velocity, high), (116, 127));
            }
            next_velocity = high + 1;
            count += 1;
        }
        assert_eq!(count, 11);
        assert_eq!(next_velocity, 128);
    }
}

#[test]
fn knob_cc_maps_each_cc_combination_to_its_recording() {
    let sfz = sfz::render(&kit::groups()).unwrap();
    for (cc, label, default) in [
        (22, "Kick Tune", 127),
        (23, "Kick Attack", 127),
        (24, "Kick Decay", 127),
        (25, "Snare Tune", 64),
        (26, "Snare Tone", 127),
        (27, "Snare Snappy", 127),
    ] {
        assert!(sfz.contains(&format!("label_cc{cc}={label}\nset_cc{cc}={default}\n")));
    }

    let steps = [
        (0, 24, "000"),
        (25, 50, "025"),
        (51, 75, "050"),
        (76, 101, "075"),
        (102, 127, "100"),
    ];
    for (key, first_cc, stem, second_axis, third_axis) in [
        (36, 22, "BassDrum909", "attack", "decay"),
        (38, 25, "SnareDrum909", "tone", "snappy"),
    ] {
        let header = format!(" key={key} amp_veltrack=100\n");
        let group = sfz
            .split("<group>")
            .find_map(|group| group.strip_prefix(&header))
            .unwrap();
        let mut regions = group.lines().filter(|line| line.starts_with("<region>"));
        let second_cc = first_cc + 1;
        let third_cc = first_cc + 2;
        for (first_low, first_high, tune) in steps {
            for (second_low, second_high, second) in steps {
                for (third_low, third_high, third) in steps {
                    let default_tune = if key == 36 { "100" } else { "050" };
                    if (tune, second, third) == (default_tune, "100", "100") {
                        continue;
                    }
                    let region = regions.next().unwrap();
                    assert!(region.starts_with(&format!(
                        "<region> lovel=1 hivel=127 locc{first_cc}={first_low} hicc{first_cc}={first_high} locc{second_cc}={second_low} hicc{second_cc}={second_high} locc{third_cc}={third_low} hicc{third_cc}={third_high} sample="
                    )));
                    assert!(region.ends_with(&format!(
                        "{stem}-tune{tune}-{second_axis}{second}-{third_axis}{third}.flac"
                    )));
                }
            }
        }
        assert_eq!(regions.next(), None);
    }
}

#[test]
fn knob_cc_maps_toms_hat_and_cymbals() {
    let sfz = sfz::render(&kit::groups()).unwrap();

    for (key, cc, label, stem) in [
        (41, 28, "Low Tom", "LowTom909"),
        (45, 30, "Mid Tom", "MidTom909"),
        (50, 102, "High Tom", "HiTom909"),
    ] {
        assert!(sfz.contains(&format!("label_cc{cc}={label} Tune\nset_cc{cc}=64\n")));
        let decay_cc = cc + 1;
        assert!(sfz.contains(&format!(
            "label_cc{decay_cc}={label} Decay\nset_cc{decay_cc}=127\n"
        )));
        let header = format!(" key={key} amp_veltrack=100\n");
        let group = sfz
            .split("<group>")
            .find(|group| group.starts_with(&header))
            .unwrap();
        let mut regions = group.lines().filter(|line| line.starts_with("<region>"));
        for index in 0..121 {
            let tune = index / 11;
            let decay = index % 11;
            if (tune, decay) == (5, 10) {
                continue;
            }
            let region = regions.next().unwrap();
            assert!(region.starts_with(&format!(
                "<region> lovel=1 hivel=127 locc{cc}={} hicc{cc}={} locc{decay_cc}={} hicc{decay_cc}={} sample=",
                tune * 128 / 11, (tune + 1) * 128 / 11 - 1,
                decay * 128 / 11, (decay + 1) * 128 / 11 - 1
            )));
            assert!(region.ends_with(&format!(
                "{stem}-tune{:03}-decay{:03}.flac",
                tune * 10,
                decay * 10
            )));
        }
        assert_eq!(regions.next(), None);
    }

    for (key, cc, label, default, stem, steps, group_suffix) in [
        (
            42,
            104,
            "Closed Hat Decay",
            127,
            "ClosedHat909-decay",
            5,
            " group=1",
        ),
        (49, 105, "Crash Tune", 64, "Crash909-tune", 11, ""),
        (51, 106, "Ride Tune", 64, "Ride909-tune", 11, ""),
    ] {
        assert!(sfz.contains(&format!("label_cc{cc}={label}\nset_cc{cc}={default}\n")));
        let header = format!(" key={key} amp_veltrack=100{group_suffix}\n");
        let group = sfz
            .split("<group>")
            .find(|group| group.starts_with(&header))
            .unwrap();
        let mut regions = group.lines().filter(|line| line.starts_with("<region>"));
        for index in 0..steps {
            let low = index * 128 / steps;
            let high = (index + 1) * 128 / steps - 1;
            if (low..=high).contains(&default) {
                continue;
            }
            let region = regions.next().unwrap();
            assert!(region.starts_with(&format!(
                "<region> lovel=1 hivel=127 locc{cc}={low} hicc{cc}={high} sample="
            )));
            assert!(region.ends_with(&format!("{stem}{:03}.flac", index * 100 / (steps - 1))));
        }
        assert_eq!(regions.next(), None);
    }
}

#[test]
fn removes_staging_when_a_required_file_is_missing_or_a_wav_is_invalid() {
    let root = tempfile::tempdir().unwrap();
    let missing = "BassDrum/BassDrum909-Flam1-Tune100-Attack100-Decay100.wav";
    for (skip, message) in [
        (Some(missing), missing),
        (Some("Readme.txt"), "ZIP 内の README を開けません"),
        (None, "FLAC に変換できません"),
    ] {
        write_archive(root.path(), &[], skip);
        let error = generate(root.path()).err().unwrap();
        assert!(error.to_string().contains(message), "{error:#}");
        let remaining: Vec<_> = fs::read_dir(root.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(remaining, [ARCHIVE_NAME]);
    }
}

#[test]
fn bundles_flac_from_zip_and_preserves_existing_output_on_retry() {
    let root = tempfile::tempdir().unwrap();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 96_000,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(&mut wav, spec).unwrap();
    for sample in [0_i32, 0x7f_ffff, -0x80_0000, -1] {
        writer.write_sample(sample).unwrap();
    }
    writer.finalize().unwrap();
    write_archive(root.path(), wav.get_ref(), None);

    let summary = generate(root.path()).unwrap();
    let output = root.path().join(KIT_NAME).join(SFZ_NAME);
    assert_eq!(summary.sfz_path, output);
    assert_eq!(summary.voices, 21);
    assert_eq!(summary.samples, 840);
    let sfz = fs::read_to_string(&output).unwrap();
    let bundle = output.parent().unwrap();
    assert_eq!(
        fs::read(bundle.join("Readme.txt")).unwrap(),
        ORIGINAL_README
    );
    assert!(!bundle.join("._Readme.txt").exists());
    let readme = fs::read_to_string(bundle.join("readme_sfz.txt")).unwrap();
    assert!(readme.contains(ARCHIVE_NAME));
    for line in sfz.lines() {
        if let Some((key, label)) = line
            .strip_prefix("label_key")
            .and_then(|s| s.split_once('='))
        {
            assert!(readme.contains(&format!("{key:>3}  {label}")));
        }
        if let Some((cc, label)) = line
            .strip_prefix("label_cc")
            .and_then(|s| s.split_once('='))
        {
            let setting = format!("set_cc{cc}=");
            let default = sfz
                .lines()
                .find_map(|line| line.strip_prefix(&setting))
                .unwrap();
            assert!(readme.contains(&format!("{cc:>3}  {label}（初期値 {default}）")));
        }
    }
    let references: BTreeSet<_> = sfz
        .lines()
        .filter_map(|line| line.split_once(" sample=").map(|(_, path)| path))
        .collect();
    assert_eq!(references.len(), summary.samples);
    for reference in references {
        assert!(reference.starts_with("Samples/") && reference.ends_with(".flac"));
        let flac = fs::read(output.parent().unwrap().join(reference)).unwrap();
        assert_eq!(&flac[..4], b"fLaC");
        let stream_info = u64::from_be_bytes(flac[18..26].try_into().unwrap());
        assert_eq!(stream_info >> 44, 96_000);
        assert_eq!((stream_info >> 36 & 31) + 1, 24);
        assert_eq!(stream_info & ((1 << 36) - 1), 4);
    }
    assert!(generate(root.path()).is_err());
    assert_eq!(fs::read_to_string(output).unwrap(), sfz);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
}
