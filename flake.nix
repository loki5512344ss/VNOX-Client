{
  description = "VNOX desktop client (Slint + Rust)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    # Pins a Rust toolchain of our own: the nixpkgs rustc of whoever builds this
    # flake can be older than the workspace minimum (Rust 1.100).
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, flake-utils, rust-overlay }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs {
          inherit system;
          overlays = [ rust-overlay.overlays.default ];
        };
        lib = pkgs.lib;
        version = (lib.importTOML ./Cargo.toml).package.version;

        # Pin the verified compiler for both package builds and the dev shell.
        rustVersion = "1.100.1";
        rustToolchain = pkgs.rust-bin.stable.${rustVersion}.minimal;
        rustPlatform = pkgs.makeRustPlatform {
          cargo = rustToolchain;
          rustc = rustToolchain;
        };

        # Libraries that are only dlopen'ed at runtime (windowing, GL, input, audio).
        runtimeLibs = with pkgs; [
          wayland
          libxkbcommon
          libglvnd
          vulkan-loader
          libx11
          libxcursor
          libxi
          libxrandr
          alsa-lib
          libpulseaudio
          pipewire
          dbus
        ];

        gstreamerPlugins = with pkgs; [
          gst_all_1.gstreamer
          gst_all_1.gst-plugins-base
          gst_all_1.gst-plugins-good
          gst_all_1.gst-plugins-bad
          libnice
          pipewire
        ];
        gstreamerPluginPath = lib.makeSearchPath "lib/gstreamer-1.0" gstreamerPlugins;

        vnox-client = rustPlatform.buildRustPackage {
          pname = "vnox-client";
          inherit version;

          # The build reads protocol/lnex.proto and the vendored patches/ crates.
          src = ./.;
          cargoLock = {
            lockFile = ./Cargo.lock;
            # Git deps (livekit rust-sdks rev d8e25a3) need explicit vendor hashes.
            outputHashes = {
              "device-info-0.1.1" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
              "libwebrtc-0.4.2" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
              "livekit-0.12.2" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
              "livekit-api-0.12.0" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
              "livekit-common-0.2.1" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
              "livekit-data-stream-0.3.1" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
              "livekit-datatrack-0.3.1" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
              "livekit-net-0.2.0" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
              "livekit-protocol-0.10.0" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
              "livekit-region-0.1.2" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
              "livekit-rpc-0.4.1" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
              "livekit-signaling-0.4.0" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
              "livekit-token-0.6.0" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
              "webrtc-sys-0.3.55" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
              "webrtc-sys-build-0.3.21" = "sha256-8+NQoBHyW1VYekk8hEzstAgXGga0MjkbHy7tjRyEDP8=";
            };
          };

          cargoBuildFlags = [ "--bin" "vnox-client" ];
          doCheck = false;

          nativeBuildInputs = with pkgs; [
            pkg-config
            protobuf
            cmake
            makeWrapper
            copyDesktopItems
          ];

          # Launcher entry: share/applications/vnox-client.desktop
          desktopItems = [
            (pkgs.makeDesktopItem {
              name = "vnox-client";
              desktopName = "VNOX";
              comment = "VNOX voice and chat client";
              exec = "vnox-client";
              terminal = false;
              categories = [ "Network" "Chat" "Audio" ];
            })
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
          ] ++ runtimeLibs ++ gstreamerPlugins;

          postFixup = ''
            wrapProgram $out/bin/vnox-client \
              --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibs} \
              --prefix GST_PLUGIN_SYSTEM_PATH_1_0 : ${gstreamerPluginPath}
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
          packages = [
            (pkgs.rust-bin.stable.${rustVersion}.default.override {
              extensions = [ "rust-src" "clippy" "rustfmt" ];
            })
            # webrtc-sys compiles its cxxbridge glue against the prebuilt
            # libwebrtc.a, which requires clang 21+ (not GCC).
            pkgs.clang_21
          ];
          # Point cc/crate build scripts at clang 21 for webrtc-sys.
          CC = "clang";
          CXX = "clang++";
          LD_LIBRARY_PATH = lib.makeLibraryPath runtimeLibs;
          GST_PLUGIN_SYSTEM_PATH_1_0 = gstreamerPluginPath;
        };

        checks.build = vnox-client;
      });
}
