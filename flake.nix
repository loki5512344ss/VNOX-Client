{
  description = "VNOX desktop client (Slint + Rust)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = nixpkgs.legacyPackages.${system};
        lib = pkgs.lib;
        version = (lib.importTOML ./Cargo.toml).package.version;

        # Libraries that are only dlopen'ed at runtime (windowing, GL, input, audio).
        runtimeLibs = with pkgs; [
          wayland
          libxkbcommon
          libglvnd
          vulkan-loader
          xorg.libX11
          xorg.libXcursor
          xorg.libXi
          xorg.libXrandr
          alsa-lib
          libpulseaudio
          pipewire
          dbus
        ];

        vnox-client = pkgs.rustPlatform.buildRustPackage {
          pname = "vnox-client";
          inherit version;

          # The build reads protocol/lnex.proto and the vendored patches/ crates.
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;

          cargoBuildFlags = [ "--bin" "vnox-client" ];
          doCheck = false;

          nativeBuildInputs = with pkgs; [
            pkg-config
            protobuf
            cmake
            makeWrapper
          ];

          buildInputs = with pkgs; [
            alsa-lib
            libopus
            systemd          # libudev
            openssl
            fontconfig
            freetype
            wayland
            libxkbcommon
            libglvnd
            dbus
            # screen-capture feature (default): gstreamer + pipewire + portal.
            gst_all_1.gstreamer
            gst_all_1.gst-plugins-base
            gst_all_1.gst-plugins-good
            gst_all_1.gst-plugins-bad
            pipewire
          ] ++ runtimeLibs;

          postFixup = ''
            wrapProgram $out/bin/vnox-client \
              --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibs}
          '';

          meta = {
            description = "VNOX desktop voice and chat client";
            license = lib.licenses.lgpl3Plus;
            mainProgram = "vnox-client";
            platforms = lib.platforms.linux;
          };
        };
      in
      {
        packages = {
          default = vnox-client;
          vnox-client = vnox-client;
        };

        apps.default = flake-utils.lib.mkApp { drv = vnox-client; name = "vnox-client"; };

        devShells.default = pkgs.mkShell {
          inputsFrom = [ vnox-client ];
          packages = [ pkgs.cargo pkgs.rustc pkgs.rustfmt pkgs.clippy ];
          LD_LIBRARY_PATH = lib.makeLibraryPath runtimeLibs;
        };

        checks.build = vnox-client;
      });
}
