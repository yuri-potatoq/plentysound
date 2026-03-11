{
  description = "Rust development environment with crane";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

    flake-parts.url = "github:hercules-ci/flake-parts";

    crane.url = "github:ipetkov/crane";

    fenix = {
      url = "github:nix-community/fenix";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # advisory-db = {
    #   url = "github:rustsec/advisory-db";
    #   flake = false;
    # };
  };

  nixConfig = {
    extra-substituters = [
      "https://cache.nixos.org"
      "https://nix-community.cachix.org"
      "https://crane.cachix.org"
      "https://plentysound.cachix.org"
    ];
    extra-trusted-public-keys = [
      "cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY="
      "nix-community.cachix.org-1:mB9FSh9qf2dCimDSUo8Zy7bkq5CX+/rkCWyvRCUSeBo="
      "crane.cachix.org-1:8Scfpmn9w+hGdXH/Q9tTLiYAE/2dnJYRJP7kl80GuRk="
      "plentysound.cachix.org-1:oEFN6pRp8p7OHrPyO20P9QqK/EJLUJRYsE2gXcgPZd8="
    ];
  };

  outputs = inputs@{ flake-parts, nixpkgs, crane, fenix, ... }:
    flake-parts.lib.mkFlake { inherit inputs; } {
      systems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];

      perSystem = { system, pkgs, ... }:
        let
          # Toolchain setup
          fenixToolchain = fenix.packages.${system}.toolchainOf {
            channel = "1.93.1";
            sha256 = "sha256-SBKjxhC6zHTu0SyJwxLlQHItzMzYZ71VCWQC2hOzpRY=";
          };

          # Minimal toolchain for production builds (no docs)
          buildToolchain = fenixToolchain.minimalToolchain;

          # Complete toolchain for dev shell (with docs and rust-src)
          devToolchain = fenixToolchain.withComponents [
            "cargo"
            "rustc"
            "rust-src"
            "rustfmt"
            "clippy"
            "rust-docs"
          ];

          # Create craneLib with toolchain and vendor filtering overlay
          craneLib = ((crane.mkLib pkgs).overrideToolchain buildToolchain)
            .overrideScope (import ./nix/crane-overlay.nix { inherit pkgs; });

          src = craneLib.cleanCargoSource ./.;

          libvosk = pkgs.callPackage ./nix/libvosk.nix { };

          commonPkgArgs = {
            inherit craneLib src;
            inherit (pkgs) lib stdenv;
            jemalloc = jemallocRuntime;
            enableJemalloc = true;
          };

          plentysound = pkgs.callPackage ./nix/package.nix commonPkgArgs;

          plentysound-full = pkgs.callPackage ./nix/package.nix (commonPkgArgs // {
            inherit libvosk;
            enableTranscriber = true;
          });

          # jemalloc for production builds (no profiling, with tikv prefix)
          jemallocRuntime = pkgs.jemalloc.overrideAttrs (old: {
            configureFlags = (old.configureFlags or []) ++ [
              "--with-jemalloc-prefix=_rjem_"
            ];
          });

          # jemalloc for dev profiling (with profiling + tikv prefix)
          jemallocProf = pkgs.jemalloc.overrideAttrs (old: {
            configureFlags = (old.configureFlags or []) ++ [
              "--enable-prof"
              "--with-jemalloc-prefix=_rjem_"
            ];
          });

          devBuildInputs = with pkgs; [
            # Rust tooling
            rust-analyzer

            # Build tooling
            pkg-config
            openssl
            libvosk
            pipewire
            dbus
            llvmPackages.libclang
            jemallocProf

            # Dev utilities
            cargo-watch
            just
            binutils
            graphviz
            inferno
            pprof
          ] ++ lib.optionals stdenv.isDarwin [
            libiconv
            darwin.apple_sdk.frameworks.Security
            darwin.apple_sdk.frameworks.SystemConfiguration
          ];
        in
        {
          packages = {
            default = plentysound;

            # Expose cargo dependencies for caching
            cargoArtifacts = plentysound.cargoArtifacts;
            cargoArtifacts-full = plentysound-full.cargoArtifacts;

            inherit plentysound plentysound-full;

            deb = pkgs.callPackage ./nix/bundlers/deb.nix { package = plentysound; };
            deb-full = pkgs.callPackage ./nix/bundlers/deb.nix {
              package = plentysound-full;
              inherit libvosk;
              enableTranscriber = true;
            };

            rpm = pkgs.callPackage ./nix/bundlers/rpm.nix { package = plentysound; };
            rpm-full = pkgs.callPackage ./nix/bundlers/rpm.nix {
              package = plentysound-full;
              inherit libvosk;
              enableTranscriber = true;
            };

            aur = pkgs.callPackage ./nix/bundlers/aur.nix { package = plentysound; };
            aur-full = pkgs.callPackage ./nix/bundlers/aur.nix {
              package = plentysound-full;
              inherit libvosk;
              enableTranscriber = true;
            };
          };

          checks = {
            inherit plentysound;

            clippy = craneLib.cargoClippy (plentysound.passthru.baseArgs // {
              inherit (plentysound.passthru) cargoArtifacts;
              cargoClippyExtraArgs = "--all-targets -- --deny warnings";
            });

            tests = craneLib.cargoTest (plentysound.passthru.baseArgs // {
              inherit (plentysound.passthru) cargoArtifacts;
            });

            fmt = craneLib.cargoFmt { inherit src; };

            # audit = craneLib.cargoAudit {
            #   inherit src advisory-db;
            # };
          };

          devShells.default = ((crane.mkLib pkgs).overrideToolchain devToolchain).devShell {
            checks = {
              inherit plentysound;
            };
            shellHook = ''
              export LD_LIBRARY_PATH="${pkgs.lib.makeLibraryPath devBuildInputs}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
              export LIBCLANG_PATH="${pkgs.llvmPackages.libclang.lib}/lib"
            '';

            packages = devBuildInputs;

            JEMALLOC_OVERRIDE = "${jemallocProf}/lib/libjemalloc.so";
            RUST_BACKTRACE = "1";
            RUST_LOG = "debug";
          };

          devShells.vm = pkgs.mkShell {
            name = "vm-dev-shell";

            buildInputs = with pkgs; [
              qemu          # qemu-system-x86_64, qemu-img
              curl          # for downloading images
              openssh       # ssh, scp
              cdrkit        # genisoimage for cloud-init ISO
            ];

            shellHook = ''
              echo "🚀 VM development environment loaded"
              echo "Available: qemu-system-x86_64, qemu-img, ssh, scp, genisoimage"
              echo ""
              echo "Usage:"
              echo "  ./scripts/vm.sh debian start    # Start Debian VM"
              echo "  ./scripts/vm.sh fedora start    # Start Fedora VM"
              echo "  ./scripts/vm.sh <distro> help   # Show all commands"
            '';
          };
        };
    };
}
