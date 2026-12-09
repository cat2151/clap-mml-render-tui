use std::fmt::Write;
use std::path::Path;

use anyhow::{bail, Context, Result};

use crate::kit::{control_changes, note_labels, CcRange, Group, Layer};

pub(super) fn render(groups: &[Group]) -> Result<String> {
    // Sforzando のディスクストリーミングでは 96 kHz / 24-bit FLAC が再生途中で途切れる。
    let mut sfz = String::from("// TR-909 Ultimate Sample Pack\n<control>\nhint_ram_based=1\n");
    for (cc, label, default) in control_changes() {
        writeln!(sfz, "label_cc{cc}={label}\nset_cc{cc}={default}").unwrap();
    }
    for (key, label) in note_labels() {
        writeln!(sfz, "label_key{key}={label}").unwrap();
    }
    sfz.push_str("\n<global> loop_mode=one_shot amp_veltrack=0\n");

    for Group {
        key,
        voice,
        layers,
        round_robin,
        velocity_gain,
    } in groups
    {
        write!(sfz, "\n<group> key={key}").unwrap();
        if *velocity_gain {
            sfz.push_str(" amp_veltrack=100");
        }
        if let Some(group) = voice.choke_group {
            write!(sfz, " group={group}").unwrap();
        }
        if let Some(group) = voice.off_by {
            write!(sfz, " off_by={group} off_mode=fast").unwrap();
        }
        if *round_robin {
            write!(sfz, " seq_length={}", layers.len()).unwrap();
        }
        sfz.push('\n');
        for (index, layer) in layers.iter().enumerate() {
            let Layer {
                low,
                high,
                sample,
                cc_ranges,
            } = layer;
            let path = Path::new(crate::flac::SAMPLES_DIR)
                .join(sample)
                .with_extension("flac");
            let path = path
                .to_str()
                .context("サンプルへの相対パスを UTF-8 で表せません")?;
            if path.contains(['\n', '\r', '<', '>', '=', '$', '"', '#']) {
                bail!("サンプルへの相対パスに SFZ で使えない文字があります: {path}");
            }
            let path = path.replace(std::path::MAIN_SEPARATOR, "/");
            write!(sfz, "<region> lovel={low} hivel={high}").unwrap();
            if *round_robin {
                write!(sfz, " seq_position={}", index + 1).unwrap();
            }
            for CcRange { cc, low, high } in cc_ranges {
                write!(sfz, " locc{cc}={low} hicc{cc}={high}").unwrap();
            }
            writeln!(sfz, " sample={path}").unwrap();
        }
    }
    Ok(sfz)
}
