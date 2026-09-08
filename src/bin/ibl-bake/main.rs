// gltf-ibl-sampler-egui/src/bin/ibl-bake/main.rs
//
// Bake one environment map from an equirectangular panorama, by calling the
// sampler library directly.
//
// The GUI re-encodes its input through the `image` crate before handing it to
// the library; that path is what clamped Radiance panoramas to LDR. This binary
// passes the file straight to `IBLLib::sample`, which loads it through STB at
// full range, and then reads the result back to check that it stayed there.

#[allow(non_camel_case_types, non_upper_case_globals, dead_code)]
mod bindgen {
    include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
}

mod ktx2;

use anyhow::{bail, Context as _, Result};
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
bake one environment map from an equirectangular panorama

usage: ibl-bake --input <panorama> --output <map.ktx2> --distribution <d> [options]
       ibl-bake --check <map.ktx2>...

required:
  -i, --input <path>          equirectangular source (.hdr, .exr, .png, ...)
  -o, --output <path>         cube map to write (.ktx2)
  -d, --distribution <name>   none | lambertian | ggx | charlie
                              none writes the unfiltered sky box; lambertian the
                              diffuse irradiance map; ggx the specular map

options:
  -r, --resolution <px>       cube map face size            [default: 1024]
  -m, --mips <n>              mip levels to write           [default: 10]
  -s, --samples <n>           samples per texel, filtered distributions only
                                                            [default: 1024]
  -f, --format <name>         b9g9r9e5 | r16f | r32f | r8   [default: b9g9r9e5]
      --lod-bias <f>          sampling LOD bias             [default: 0]
      --lut <path>            also write the BRDF lookup table (not valid with
                              --distribution none, which produces no LUT)
      --no-verify             skip the clamp check on the written file
      --debug                 let the library print its Vulkan progress
  -h, --help                  this text

  --check <map.ktx2>...       bake nothing; read the named maps back and run the
                              clamp check on them

The clamp check reads the written file back and fails when the level 0 values
pile up against an exact ceiling of 1.0 -- both the maximum and the 99.9th
percentile sitting on it. That plateau is what an LDR conversion leaves behind.
A dim map is not a clamped one: a diffuse map of a night sky peaks well under
1.0 and is correct.
";

#[derive(Clone, Copy, PartialEq)]
enum Distribution {
    None,
    Lambertian,
    Ggx,
    Charlie,
}

impl Distribution {
    fn parse(name: &str) -> Result<Self> {
        Ok(match name.to_ascii_lowercase().as_str() {
            "none" => Distribution::None,
            "lambertian" | "diffuse" => Distribution::Lambertian,
            "ggx" | "specular" => Distribution::Ggx,
            "charlie" | "sheen" => Distribution::Charlie,
            other => bail!("unknown distribution `{other}`; expected none, lambertian, ggx or charlie"),
        })
    }

    fn to_raw(self) -> bindgen::IBLLib_Distribution {
        match self {
            Distribution::None => bindgen::IBLLib_Distribution_None,
            Distribution::Lambertian => bindgen::IBLLib_Distribution_Lambertian,
            Distribution::Ggx => bindgen::IBLLib_Distribution_GGX,
            Distribution::Charlie => bindgen::IBLLib_Distribution_Charlie,
        }
    }
}

#[derive(Clone, Copy)]
struct Format(bindgen::IBLLib_OutputFormat);

impl Format {
    fn parse(name: &str) -> Result<Self> {
        Ok(Format(match name.to_ascii_lowercase().as_str() {
            "b9g9r9e5" | "e5" => bindgen::IBLLib_OutputFormat_B9G9R9E5_UFLOAT,
            "r16f" | "r16g16b16a16_sfloat" => bindgen::IBLLib_OutputFormat_R16G16B16A16_SFLOAT,
            "r32f" | "r32g32b32a32_sfloat" => bindgen::IBLLib_OutputFormat_R32G32B32A32_SFLOAT,
            "r8" | "r8g8b8a8_unorm" => bindgen::IBLLib_OutputFormat_R8G8B8A8_UNORM,
            other => bail!("unknown format `{other}`; expected b9g9r9e5, r16f, r32f or r8"),
        }))
    }
}

struct Args {
    input: PathBuf,
    output: PathBuf,
    distribution: Distribution,
    lut: Option<PathBuf>,
    resolution: u32,
    mips: u32,
    samples: u32,
    format: Format,
    lod_bias: f32,
    verify: bool,
    debug: bool,
}

fn parse_args() -> Result<Option<Args>> {
    let mut input = None;
    let mut output = None;
    let mut distribution = None;
    let mut lut = None;
    let mut resolution = 1024;
    let mut mips = 10;
    let mut samples = 1024;
    let mut format = Format(bindgen::IBLLib_OutputFormat_B9G9R9E5_UFLOAT);
    let mut lod_bias = 0.0;
    let mut verify = true;
    let mut debug = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        // Every flag below that takes a value reads the next argument through
        // this, so a missing value names the flag it belongs to.
        let mut value = |flag: &str| -> Result<String> {
            args.next()
                .with_context(|| format!("{flag} needs a value"))
        };
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Ok(None);
            }
            "-i" | "--input" => input = Some(PathBuf::from(value(&arg)?)),
            "-o" | "--output" => output = Some(PathBuf::from(value(&arg)?)),
            "-d" | "--distribution" => distribution = Some(Distribution::parse(&value(&arg)?)?),
            "--lut" => lut = Some(PathBuf::from(value(&arg)?)),
            "-r" | "--resolution" => resolution = value(&arg)?.parse().context("--resolution")?,
            "-m" | "--mips" => mips = value(&arg)?.parse().context("--mips")?,
            "-s" | "--samples" => samples = value(&arg)?.parse().context("--samples")?,
            "-f" | "--format" => format = Format::parse(&value(&arg)?)?,
            "--lod-bias" => lod_bias = value(&arg)?.parse().context("--lod-bias")?,
            "--no-verify" => verify = false,
            "--debug" => debug = true,
            other => bail!("unknown argument `{other}`; --help lists them"),
        }
    }

    Ok(Some(Args {
        input: input.context("--input is required")?,
        output: output.context("--output is required")?,
        distribution: distribution.context("--distribution is required")?,
        lut,
        resolution,
        mips,
        samples,
        format,
        lod_bias,
        verify,
        debug,
    }))
}

fn c_path(path: &Path, what: &str) -> Result<CString> {
    let text = path
        .to_str()
        .with_context(|| format!("{what} path is not valid UTF-8: {}", path.display()))?;
    CString::new(text).with_context(|| format!("{what} path contains a NUL byte"))
}

fn result_message(code: bindgen::IBLLib_Result) -> &'static str {
    match code {
        bindgen::IBLLib_Result_VulkanInitializationFailed => "Vulkan initialization failed",
        bindgen::IBLLib_Result_VulkanError => "Vulkan error",
        bindgen::IBLLib_Result_InputPanoramaFileNotFound => "input panorama not found",
        bindgen::IBLLib_Result_ShaderFileNotFound => "shader file not found",
        bindgen::IBLLib_Result_ShaderCompilationFailed => "shader compilation failed",
        bindgen::IBLLib_Result_FileNotFound => "file not found",
        bindgen::IBLLib_Result_InvalidArgument => {
            "invalid argument (a LUT path asks for a lookup table, which an \
             unfiltered `none` bake does not produce)"
        }
        bindgen::IBLLib_Result_KtxError => "KTX error",
        bindgen::IBLLib_Result_StbError => "STB error loading the panorama",
        _ => "unknown error",
    }
}

fn bake(args: &Args) -> Result<()> {
    if !args.input.exists() {
        bail!("input panorama does not exist: {}", args.input.display());
    }
    if let Some(parent) = args.output.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            bail!("output directory does not exist: {}", parent.display());
        }
    }

    let input = c_path(&args.input, "input")?;
    let output = c_path(&args.output, "output")?;
    let lut = args.lut.as_deref().map(|path| c_path(path, "LUT")).transpose()?;

    let code = unsafe {
        bindgen::IBLLib_sample(
            input.as_ptr(),
            output.as_ptr(),
            lut.as_ref().map_or(std::ptr::null(), |lut| lut.as_ptr()),
            args.distribution.to_raw(),
            args.resolution,
            args.mips,
            args.samples,
            args.format.0,
            args.lod_bias,
            args.debug,
        )
    };

    if code != bindgen::IBLLib_Result_Success {
        bail!("IBLLib::sample returned {code}: {}", result_message(code));
    }
    Ok(())
}

/// `--check`: measure maps that already exist, without baking anything.
fn check_only(paths: &[String]) -> ExitCode {
    if paths.is_empty() {
        eprintln!("ibl-bake: --check needs at least one .ktx2 file");
        return ExitCode::FAILURE;
    }

    let mut all_clean = true;
    for path in paths {
        let (report, outcome) = ktx2::verify(Path::new(path));
        print!("{report}");
        if let Err(error) = outcome {
            eprintln!("ibl-bake: {error:#}");
            all_clean = false;
        }
    }

    if all_clean {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.first().is_some_and(|arg| arg == "--check") {
        return check_only(&argv[1..]);
    }

    let args = match parse_args() {
        Ok(Some(args)) => args,
        Ok(None) => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ibl-bake: {error:#}");
            eprintln!("try --help");
            return ExitCode::FAILURE;
        }
    };

    if let Err(error) = bake(&args) {
        eprintln!("ibl-bake: {error:#}");
        return ExitCode::FAILURE;
    }
    println!("wrote {}", args.output.display());

    if args.verify {
        let (report, outcome) = ktx2::verify(&args.output);
        print!("{report}");
        if let Err(error) = outcome {
            eprintln!("ibl-bake: {error:#}");
            eprintln!(
                "ibl-bake: the file is left in place at {} for inspection",
                args.output.display()
            );
            return ExitCode::FAILURE;
        }
    }

    ExitCode::SUCCESS
}
