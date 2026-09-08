# The development shell for this fork: the native libraries the build needs and
# the ones the binary opens at run time on Linux, declared once here and entered
# by `nix develop` or by direnv through .envrc. The Rust toolchain is not in it
# -- the machine's is used, as in the other repos.
#
# Nothing here supplies Vulkan *headers* or CMake. The sampler's C++ is compiled
# by build.rs through the `cc` crate against the copies vendored in the
# glTF-IBL-Sampler submodule (thirdparty/Vulkan-Headers, thirdparty/volk,
# thirdparty/stb), so the LunarG SDK that SETUP.md installs on the Mac has no
# Linux counterpart and is not wanted.
#
# WHAT EACH LIBRARY IS FOR, so that the list can be edited with confidence:
#   vulkan-loader              volk dlopen's libvulkan.so.1 at run time; the
#                              sampler does all of its work on the GPU
#   libGL                      eframe 0.27's glow backend, opened at run time
#   wayland, libxkbcommon      windowing and keyboard (winit)
#   libx11, libxcursor, libxi, libxrandr   the X11 fallback (winit)
#   gtk3                       the file-open and file-save dialogs. rfd 0.12
#                              defaults to its gtk3 backend on Linux, so
#                              glib-sys runs pkg-config for glib-2.0 at build
#                              time and the binary links GTK. Later rfd
#                              releases default to xdg-portal and would not
#                              need this; the pin here follows Cargo.toml
#                              rather than changing it.
#
# rustPlatform.bindgenHook sets LIBCLANG_PATH and BINDGEN_EXTRA_CLANG_ARGS for
# build.rs, which runs bindgen 0.69 over wrapper.h. The C++ compiler is
# stdenv's. LD_LIBRARY_PATH is set outright rather than appended to: these are
# the complete set the binary opens at run time, and a value inherited from the
# host would put its own vulkan-loader or libGL first.
{
  description = "glTF IBL sampler development shell";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs =
    {
      nixpkgs,
      flake-utils,
      ...
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        pkgs = nixpkgs.legacyPackages.${system};
        inherit (pkgs) lib stdenv;

        linuxLibraries = with pkgs; [
          vulkan-loader
          libGL
          wayland
          libxkbcommon
          libx11
          libxcursor
          libxi
          libxrandr
          gtk3
        ];
      in
      {
        devShells.default = pkgs.mkShell (
          {
            nativeBuildInputs = [
              pkgs.pkg-config
            ]
            ++ lib.optionals stdenv.isLinux [
              pkgs.rustPlatform.bindgenHook
            ];
            buildInputs = lib.optionals stdenv.isLinux linuxLibraries;
          }
          // lib.optionalAttrs stdenv.isLinux {
            LD_LIBRARY_PATH = lib.makeLibraryPath linuxLibraries;

            # GTK looks its settings schemas up through XDG_DATA_DIRS, and the
            # file dialogs abort without them:
            #
            #   GLib-GIO-ERROR: Settings schema
            #   'org.gtk.Settings.FileChooser' is not installed
            #
            # gtk3's setup hook exports GSETTINGS_SCHEMAS_PATH but does not put
            # it on XDG_DATA_DIRS, and a desktop session's own value is no help:
            # it carries whichever GTK the host uses, which on a KDE machine is
            # gtk4, while this shell links gtk3. Prepended rather than replaced,
            # so the session's icon themes and .desktop files still resolve.
            shellHook = ''
              export XDG_DATA_DIRS="$GSETTINGS_SCHEMAS_PATH''${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"
            '';
          }
        );
      }
    );
}
