// gltf-ibl-sampler-egui/src/bin/ibl-bake/ktx2.rs
//
// Just enough KTX2 to read a written map back and measure it.
//
// The measurement that matters is the shape of the value distribution, not its
// height. An LDR conversion leaves a plateau: the maximum sits at exactly 1.0
// and so does the 99.9th percentile, because everything brighter was folded
// onto the ceiling. A correct map of a dim scene has a low maximum too, but its
// percentiles fall away below it.

use anyhow::{bail, Context as _, Result};
use std::fmt::Write as _;
use std::path::Path;

const IDENTIFIER: [u8; 12] = [
    0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
];

const VK_FORMAT_R8G8B8A8_UNORM: u32 = 37;
const VK_FORMAT_R16G16B16A16_SFLOAT: u32 = 97;
const VK_FORMAT_R32G32B32A32_SFLOAT: u32 = 109;
const VK_FORMAT_E5B9G9R9_UFLOAT_PACK32: u32 = 123;

/// How close to 1.0 counts as sitting on the ceiling. The clamp lands on it
/// exactly in every format that can represent it; the tolerance is only so a
/// format that rounds does not slip past.
const CEILING_EPSILON: f32 = 1e-5;

struct Level {
    byte_offset: u64,
    byte_length: u64,
}

struct File {
    format: u32,
    width: u32,
    height: u32,
    faces: u32,
    levels: Vec<Level>,
    data: Vec<u8>,
}

fn u32_at(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset + 4].try_into().expect("4 bytes"))
}

fn u64_at(data: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(data[offset..offset + 8].try_into().expect("8 bytes"))
}

fn read(path: &Path) -> Result<File> {
    let data = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    if data.len() < 80 || data[..12] != IDENTIFIER {
        bail!("{} is not a KTX2 file", path.display());
    }

    let format = u32_at(&data, 12);
    let width = u32_at(&data, 20);
    let height = u32_at(&data, 24);
    let faces = u32_at(&data, 36);
    // A level count of zero means the file carries one level and expects the
    // loader to generate the rest.
    let level_count = u32_at(&data, 40).max(1) as usize;
    let supercompression = u32_at(&data, 44);
    if supercompression != 0 {
        bail!("supercompression scheme {supercompression} is not supported by this check");
    }

    let index_start = 80;
    let index_end = index_start + level_count * 24;
    if data.len() < index_end {
        bail!("{} is truncated: no level index", path.display());
    }

    let mut levels = Vec::with_capacity(level_count);
    for i in 0..level_count {
        let entry = index_start + i * 24;
        let byte_offset = u64_at(&data, entry);
        let byte_length = u64_at(&data, entry + 8);
        let end = byte_offset
            .checked_add(byte_length)
            .context("level extent overflows")?;
        if end > data.len() as u64 {
            bail!("{} is truncated: level {i} runs past the end", path.display());
        }
        levels.push(Level {
            byte_offset,
            byte_length,
        });
    }

    Ok(File {
        format,
        width,
        height,
        faces,
        levels,
        data,
    })
}

fn format_name(format: u32) -> &'static str {
    match format {
        VK_FORMAT_R8G8B8A8_UNORM => "R8G8B8A8_UNORM",
        VK_FORMAT_R16G16B16A16_SFLOAT => "R16G16B16A16_SFLOAT",
        VK_FORMAT_R32G32B32A32_SFLOAT => "R32G32B32A32_SFLOAT",
        VK_FORMAT_E5B9G9R9_UFLOAT_PACK32 => "B9G9R9E5_UFLOAT",
        _ => "unrecognized format",
    }
}

fn f16_to_f32(half: u16) -> f32 {
    let sign = if half & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exponent = ((half >> 10) & 0x1F) as i32;
    let mantissa = (half & 0x03FF) as f32;
    match exponent {
        0 => sign * mantissa * 2.0f32.powi(-24),
        31 if mantissa == 0.0 => sign * f32::INFINITY,
        31 => f32::NAN,
        _ => sign * (1.0 + mantissa / 1024.0) * 2.0f32.powi(exponent - 15),
    }
}

/// The colour channels of one mip level, alpha dropped.
fn channels(format: u32, bytes: &[u8]) -> Vec<f32> {
    match format {
        VK_FORMAT_E5B9G9R9_UFLOAT_PACK32 => {
            let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
            for pixel in bytes.chunks_exact(4) {
                let packed = u32::from_le_bytes(pixel.try_into().expect("4 bytes"));
                // Nine-bit mantissas over a five-bit exponent shared by all
                // three channels, biased by 15 and by the mantissa width.
                let scale = 2.0f32.powi(((packed >> 27) & 0x1F) as i32 - 15 - 9);
                out.push((packed & 0x1FF) as f32 * scale);
                out.push(((packed >> 9) & 0x1FF) as f32 * scale);
                out.push(((packed >> 18) & 0x1FF) as f32 * scale);
            }
            out
        }
        VK_FORMAT_R16G16B16A16_SFLOAT => {
            let mut out = Vec::with_capacity(bytes.len() / 8 * 3);
            for pixel in bytes.chunks_exact(8) {
                for channel in pixel[..6].chunks_exact(2) {
                    out.push(f16_to_f32(u16::from_le_bytes(
                        channel.try_into().expect("2 bytes"),
                    )));
                }
            }
            out
        }
        VK_FORMAT_R32G32B32A32_SFLOAT => {
            let mut out = Vec::with_capacity(bytes.len() / 16 * 3);
            for pixel in bytes.chunks_exact(16) {
                for channel in pixel[..12].chunks_exact(4) {
                    out.push(f32::from_le_bytes(channel.try_into().expect("4 bytes")));
                }
            }
            out
        }
        VK_FORMAT_R8G8B8A8_UNORM => {
            let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
            for pixel in bytes.chunks_exact(4) {
                out.extend(pixel[..3].iter().map(|&c| c as f32 / 255.0));
            }
            out
        }
        _ => Vec::new(),
    }
}

struct Stats {
    max: f32,
    max_luminance: f32,
    mean: f32,
    p99_9: f32,
}

fn measure(mut values: Vec<f32>) -> Option<Stats> {
    if values.is_empty() {
        return None;
    }

    let mut max = f32::NEG_INFINITY;
    let mut max_luminance = f32::NEG_INFINITY;
    let mut total = 0.0f64;
    for pixel in values.chunks_exact(3) {
        let luminance = 0.2126 * pixel[0] + 0.7152 * pixel[1] + 0.0722 * pixel[2];
        max_luminance = max_luminance.max(luminance);
        for &channel in pixel {
            max = max.max(channel);
            total += channel as f64;
        }
    }

    let count = values.len();
    let mean = (total / count as f64) as f32;
    let rank = ((count - 1) as f64 * 0.999).round() as usize;
    let (_, p99_9, _) = values.select_nth_unstable_by(rank, f32::total_cmp);

    Some(Stats {
        max,
        max_luminance,
        mean,
        p99_9: *p99_9,
    })
}

fn on_ceiling(value: f32) -> bool {
    (value - 1.0).abs() <= CEILING_EPSILON
}

/// Read a written map back and measure it. The report describes what is there
/// whether or not the check passes -- the per-level numbers are the diagnostic,
/// so a failure must not swallow them.
pub fn verify(path: &Path) -> (String, Result<()>) {
    let mut report = String::new();
    let outcome = verify_into(path, &mut report);
    (report, outcome)
}

/// Fails when the values are piled against an LDR ceiling.
fn verify_into(path: &Path, report: &mut String) -> Result<()> {
    let file = read(path)?;

    writeln!(
        *report,
        "verify: {}x{}, {} face(s), {} level(s), {}",
        file.width,
        file.height,
        file.faces,
        file.levels.len(),
        format_name(file.format)
    )
    .expect("writing to a String");

    if file.format == VK_FORMAT_R8G8B8A8_UNORM {
        report.push_str(
            "  R8G8B8A8_UNORM cannot hold a value above 1.0, so there is no clamp to detect\n",
        );
        return Ok(());
    }
    if format_name(file.format) == "unrecognized format" {
        bail!(
            "cannot check {}: vkFormat {} is not one this tool decodes; pass --no-verify to skip",
            path.display(),
            file.format
        );
    }

    let mut first: Option<Stats> = None;
    for (index, level) in file.levels.iter().enumerate() {
        let start = level.byte_offset as usize;
        let bytes = &file.data[start..start + level.byte_length as usize];
        let Some(stats) = measure(channels(file.format, bytes)) else {
            bail!("level {index} of {} is empty", path.display());
        };
        writeln!(
            *report,
            "  level {index}: max {:.4}  maxlum {:.4}  mean {:.5}  p99.9 {:.4}",
            stats.max, stats.max_luminance, stats.mean, stats.p99_9
        )
        .expect("writing to a String");
        if index == 0 {
            first = Some(stats);
        }
    }

    let base = first.context("no levels to check")?;
    if on_ceiling(base.max) && on_ceiling(base.p99_9) {
        bail!(
            "{} looks clamped: level 0 has a maximum of {:.4} and a 99.9th percentile of {:.4}, \
             both sitting on 1.0. That plateau is what an LDR conversion leaves behind -- a map \
             with real range falls away below its peak",
            path.display(),
            base.max,
            base.p99_9
        );
    }

    report.push_str("  no clamp: the values are not piled against 1.0\n");
    Ok(())
}
