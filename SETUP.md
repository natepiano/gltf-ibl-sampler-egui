# glTF IBL Sampler Setup Guide

This guide explains how to set up and run the glTF IBL Sampler tool.
[Mac](#mac) needs the LunarG Vulkan SDK installed by hand; [Linux](#linux)
needs nothing installed at all.

## Mac

> **The SDK is no longer installed on Nate's Mac.** It was removed on
> 2026-09-08 once the sampler ran on natedev: it had never been used here (the
> project has never been built on the Mac, and `libvulkan.dylib` was never read
> after its own install date). Linux is the supported path now — see
> [Linux](#linux), which needs nothing installed. These steps still work, but on
> that machine they start with a 2.4 GB download rather than with a path that
> already exists.

### Installation Steps

#### 1. Install Vulkan SDK

1. Visit the Vulkan SDK download page: https://vulkan.lunarg.com/sdk/home
2. Select your operating system and download the latest version for MacOS
3. Run the downloaded package installer

#### 2. Set Environment Variables

After installing the Vulkan SDK, add it to your path by modifying your shell configuration file:

##### For macOS (zsh)

Add the following to your `~/.zshrc`:

```sh
# Setup MoltenVK and Vulkan SDK environment variables
# This configures paths for Vulkan development on macOS using MoltenVK (Metal-based Vulkan implementation)
source ~/VulkanSDK/1.4.309.0/setup-env.sh &>/dev/null || echo "MoltenVK setup script not found
```
(make sure the path matches your installation)

Then apply the changes:

```sh
source ~/.zshrc
```

#### 3. Clone and Run the Repository

1. Fork the repository on GitHub if you want to make and save your own changes
2. Clone your fork (or the original repository):

```sh
git clone https://github.com/yourusername/gltf-ibl-sampler-egui.git
cd gltf-ibl-sampler-egui
```

3. Build and run the project:

```sh
cargo run --release
```

### Troubleshooting

- If you encounter errors about missing Vulkan components, ensure your environment variables are set correctly
- Verify the Vulkan SDK is installed properly by running `vulkaninfo` in your terminal
- For macOS users: Make sure you have run `source ~/.zshrc` or started a new terminal session after updating environment variables


## Linux

Nothing is installed by hand and no `~/.zshrc` line is involved. `flake.nix` in
this repository declares everything, so a checkout builds and runs as it
stands:

```sh
git clone --recurse-submodules https://github.com/natepiano/gltf-ibl-sampler-egui.git
cd gltf-ibl-sampler-egui
nix develop --command cargo run --release
```

With direnv, `direnv allow` enters the same shell on `cd` and plain
`cargo run --release` works.

### Why there is no SDK step

The Mac instructions above install the LunarG SDK for two separate reasons, and
neither one applies here.

Vulkan *headers* are not needed: `build.rs` compiles the sampler's C++ through
the `cc` crate against the copies vendored in the `glTF-IBL-Sampler` submodule
(`thirdparty/Vulkan-Headers`, `thirdparty/volk`, `thirdparty/stb`). There is no
CMake step either — upstream dropped it.

A Vulkan *loader* is needed, because volk calls `dlopen` on `libvulkan.so.1` at
run time, and the shell puts `vulkan-loader` on `LD_LIBRARY_PATH`. The driver
itself comes from the system, so a machine with a working GPU driver needs
nothing further.

### What the shell provides

| | |
|---|---|
| `stdenv` C++ compiler | compiles the vendored sampler sources |
| `rustPlatform.bindgenHook` | `LIBCLANG_PATH` and clang args for bindgen 0.69 |
| `pkg-config` | finds the libraries below at build time |
| `vulkan-loader` | volk `dlopen`s it at run time |
| `libGL` | eframe 0.27's glow backend |
| `wayland`, `libxkbcommon` | windowing and keyboard (winit) |
| `libx11`, `libxcursor`, `libxi`, `libxrandr` | the X11 fallback (winit) |
| `gtk3` | the file dialogs — `rfd` 0.12 defaults to its gtk3 backend on Linux, so `glib-sys` runs pkg-config for `glib-2.0` and the build fails without it |

### MoltenVK and portability extensions

`lib/source/vkHelper.cpp` opts in to portability drivers so that MoltenVK is
visible on the Mac. Those three lines are guarded by `#ifdef __APPLE__`,
because one of them is fatal anywhere else: `VK_KHR_portability_subset` is a
device extension that only portability implementations expose, and asking a
native driver for it makes `vkCreateDevice` return
`VK_ERROR_EXTENSION_NOT_PRESENT` (-7). Off Apple the code falls back to
upstream's behaviour, which enables no instance and no device extensions at
all — correct for a sampler that renders headlessly and creates no swapchain.

The instance-side half is merely redundant rather than fatal:
`VK_KHR_portability_enumeration` is implemented by the Khronos loader itself
and *is* present on Linux.

### How the input reaches the sampler

The library loads the panorama itself, through STB, at full range. When the
input is already a Radiance `.hdr` inside the requested maximum size, the GUI
hands it that path unchanged, so the window and the upstream `cli` produce the
same output from the same file.

Anything else is decoded, resized to fit, and re-encoded to a temporary `.hdr`
first. Two clamps used to live in that path and both are fixed: the decode went
through a general reader that returned `Rgb8`, pinning the peak at 1.0, and now
uses `HdrDecoder` for `Rgb32F`; the resize ran unconditionally and upscaled a
2048x1024 panorama to 4096x2048, and now runs only when the image is genuinely
too large.

One limit remains. `image` 0.24 clamps `f32` channels to 1.0 during `resize`,
so an HDR panorama *larger* than the requested maximum still loses its range on
the way through. Raise the maximum above the input's size to avoid it, or use
the upstream `cli`, which never resizes. Closing it properly needs a resampler
that keeps `f32`.

## Notes

- The application requires a system with Vulkan support (either native or through MoltenVK on macOS)
- Performance will be best on systems with dedicated GPUs
