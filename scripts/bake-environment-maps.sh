#!/usr/bin/env bash
#
# Bake the three environment maps a renderer needs from one equirectangular
# panorama: the unfiltered sky box, the diffuse irradiance map, and the
# specular map.
#
# The parameters below are the recipe, kept here so a regeneration months from
# now produces the same files. `ibl-bake` reads each written file back and fails
# if its values are piled against an LDR ceiling; that check is the reason this
# script exists rather than three remembered commands.

set -euo pipefail

RESOLUTION=1024
SAMPLES=1024
FORMAT=b9g9r9e5
LOD_BIAS=0
OUTPUT_DIR=
VERIFY=1

usage() {
	cat <<'USAGE'
bake the three environment maps from one panorama

usage: bake-environment-maps.sh [options] <panorama>

  <panorama>                 equirectangular source (.hdr, .exr, .png, ...)

options:
  -o, --output-dir <dir>     where to write     [default: alongside the source]
  -r, --resolution <px>      cube map face size [default: 1024]
  -s, --samples <n>          samples per texel  [default: 1024]
      --no-verify            skip the clamp check on each written file
  -h, --help                 this text

Writes, for a source named <stem>.hdr:

  <stem>_cubemap.ktx2    unfiltered sky box, 10 mips
  <stem>_diffuse.ktx2    Lambertian irradiance, 1 mip
  <stem>_specular.ktx2   GGX, 10 mips, roughness across the chain

The sky box takes no BRDF lookup table: one is only produced for a filtered
distribution.
USAGE
}

while [ $# -gt 0 ]; do
	case "$1" in
	-h | --help)
		usage
		exit 0
		;;
	-o | --output-dir)
		OUTPUT_DIR="$2"
		shift 2
		;;
	-r | --resolution)
		RESOLUTION="$2"
		shift 2
		;;
	-s | --samples)
		SAMPLES="$2"
		shift 2
		;;
	--no-verify)
		VERIFY=0
		shift
		;;
	-*)
		echo "bake-environment-maps: unknown option $1" >&2
		usage >&2
		exit 2
		;;
	*)
		if [ -n "${PANORAMA:-}" ]; then
			echo "bake-environment-maps: only one panorama at a time" >&2
			exit 2
		fi
		PANORAMA="$1"
		shift
		;;
	esac
done

if [ -z "${PANORAMA:-}" ]; then
	usage >&2
	exit 2
fi
if [ ! -f "$PANORAMA" ]; then
	echo "bake-environment-maps: no such file: $PANORAMA" >&2
	exit 1
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
STEM="$(basename "$PANORAMA")"
STEM="${STEM%.*}"
if [ -z "$OUTPUT_DIR" ]; then
	OUTPUT_DIR="$(cd "$(dirname "$PANORAMA")" && pwd)"
fi
mkdir -p "$OUTPUT_DIR"

VERIFY_FLAG=()
if [ "$VERIFY" -eq 0 ]; then
	VERIFY_FLAG=(--no-verify)
fi

echo "building ibl-bake"
cargo build --release --quiet --manifest-path "$REPO_ROOT/Cargo.toml" --bin ibl-bake
BAKE="$REPO_ROOT/target/release/ibl-bake"

bake() {
	local name="$1" distribution="$2" mips="$3"
	local output="$OUTPUT_DIR/${STEM}_${name}.ktx2"
	echo
	echo "=== $name: $distribution, $mips mip(s) ==="
	"$BAKE" \
		--input "$PANORAMA" \
		--output "$output" \
		--distribution "$distribution" \
		--resolution "$RESOLUTION" \
		--mips "$mips" \
		--samples "$SAMPLES" \
		--format "$FORMAT" \
		--lod-bias "$LOD_BIAS" \
		"${VERIFY_FLAG[@]+"${VERIFY_FLAG[@]}"}"
}

bake cubemap none 10
bake diffuse lambertian 1
bake specular ggx 10

echo
echo "=== wrote to $OUTPUT_DIR ==="
ls -l "$OUTPUT_DIR/${STEM}_cubemap.ktx2" "$OUTPUT_DIR/${STEM}_diffuse.ktx2" "$OUTPUT_DIR/${STEM}_specular.ktx2"
