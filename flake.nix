{
  description = "STAR/MESSAGES — Messages (iMessage and SMS) from a Mac over SSH";
  inputs.nixpkgs.url = "nixpkgs/nixos-unstable";
  inputs.flake-utils.url = "github:numtide/flake-utils";
  outputs = { self, nixpkgs, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs { inherit system; };
        # wgpu opens the Vulkan loader at run time, so it is not linked and the
        # linker would not record where it lives. Record it, so GPU rendering
        # works outside this shell too. The loader then finds the system's
        # own GPU driver.
        gpuLibraries = pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [ pkgs.vulkan-loader pkgs.wayland pkgs.libxkbcommon ];
        gpuRpath = pkgs.lib.makeLibraryPath gpuLibraries;
        # The system's own Vulkan drivers are built for its C library and
        # named without a path, so this Nix-built program cannot load them.
        # Mesa's hardware drivers from the same nixpkgs can; the binary
        # remembers them and adds them to the loader's list (see main.rs).
        vulkanDrivers = pkgs.lib.optionalString pkgs.stdenv.hostPlatform.isLinux
          (pkgs.lib.concatMapStringsSep ":" (n: "${pkgs.mesa}/share/vulkan/icd.d/${n}_icd.${pkgs.stdenv.hostPlatform.parsed.cpu.name}.json")
            [ "radeon" "intel" "nouveau" ]);
        # Videos play in the window through CORE's media frontend: FFmpeg
        # decodes (its bindings are generated with clang) and CPAL plays the
        # sound through ALSA. Nix's ALSA reaches PipeWire only through these
        # plugins; the binary remembers where they are (see main.rs).
        alsaPluginDir = if pkgs.stdenv.hostPlatform.isLinux then pkgs.runCommand "starmessages-alsa-plugins" { } ''
          mkdir -p $out
          ln -s ${pkgs.pipewire}/lib/alsa-lib/*.so $out/
          ln -s ${pkgs.alsa-plugins}/lib/alsa-lib/*.so $out/
        '' else "";
        mediaEnv = {
          LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
          BINDGEN_EXTRA_CLANG_ARGS = "-I${pkgs.ffmpeg.dev}/include";
          STARMESSAGES_ALSA_PLUGIN_DIR = "${alsaPluginDir}";
          STARMESSAGES_VULKAN_DRIVERS = vulkanDrivers;
        };
        mediaInputs = [ pkgs.ffmpeg ] ++ pkgs.lib.optional pkgs.stdenv.hostPlatform.isLinux pkgs.alsa-lib;
      in {
        devShells.default = pkgs.mkShell (mediaEnv // {
          packages = with pkgs; [ rustc cargo rustfmt clippy pkg-config clang ];
          buildInputs = mediaInputs;
          NIX_LDFLAGS = pkgs.lib.optionalString (gpuLibraries != [ ]) "-rpath ${gpuRpath}";
        });
        packages.default = pkgs.rustPlatform.buildRustPackage (mediaEnv // {
          pname = "starmessages";
          version = "0.1.0";
          src = self;
          nativeBuildInputs = [ pkgs.pkg-config pkgs.clang ];
          buildInputs = mediaInputs;
          cargoLock = {
            lockFile = ./Cargo.lock;
            allowBuiltinFetchGit = true;
          };
          postFixup = pkgs.lib.optionalString (gpuLibraries != [ ]) ''
            patchelf --add-rpath ${gpuRpath} $out/bin/starmessages
          '';
        });
      });
}
