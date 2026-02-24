{
  craneLib,
  src,
  lib,
  pkg-config,
  pipewire,
  dbus,
  llvmPackages,
  glibc,
  libiconv ? null,
  darwin ? null,
  stdenv,
  libvosk ? null,
  enableTranscriber ? false,
  cargo-vendor-filterer,
  cargo,
  rustc,
  cacert,
}:

let
  # Create a platform-filtered vendor directory using cargo-vendor-filterer
  # This is a fixed-output derivation with network access to download and filter dependencies
  # This reduces download size from ~180MB by excluding Windows/macOS dependencies
  filteredVendorDir = stdenv.mkDerivation {
    name = "plentysound-vendor-filtered";
    inherit src;

    nativeBuildInputs = [ cargo-vendor-filterer cargo rustc cacert ];

    # Allow network access (required for fixed-output derivations)
    __impureHostDeps = lib.optional stdenv.isDarwin "/usr/lib/libSystem.B.dylib";
    impureEnvVars = [ "http_proxy" "https_proxy" "ftp_proxy" "all_proxy" "no_proxy" ];

    # SSL certificates (both variables for compatibility)
    SSL_CERT_FILE = "${cacert}/etc/ssl/certs/ca-bundle.crt";
    NIX_SSL_CERT_FILE = "${cacert}/etc/ssl/certs/ca-bundle.crt";

    # Override unpackPhase to handle directory source correctly
    unpackPhase = ''
      cp -r $src/* .
      chmod -R u+w .
    '';

    buildPhase = ''
      export CARGO_HOME=$(mktemp -d)

      # Run cargo-vendor-filterer to download and filter dependencies
      # Platform configuration is read from Cargo.toml [workspace.metadata.vendor-filter]
      cargo vendor-filterer vendor

      # Move to output
      mkdir -p $out
      cp -r vendor/* $out/

      # Create cargo config for crane to use this vendor directory
      mkdir -p $out/.cargo
      cat > $out/.cargo/config.toml <<EOF
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "."
EOF
    '';

    dontInstall = true;

    outputHashMode = "recursive";
    outputHashAlgo = "sha256";
    outputHash = "sha256-1tfCjm6D0vrsybP8Sv3JfCU+yEHe1HTojqBSK7VroOM=";
  };

  baseArgs = {
    inherit src;
    cargoVendorDir = filteredVendorDir;
    pname = "plentysound";
    version = "0.1.0";
    strictDeps = true;

    # Skip unnecessary build steps for faster builds
    doCheck = false;  # Skip tests
    doDoc = false;    # Skip documentation

    nativeBuildInputs = [ pkg-config ];
    buildInputs = [
      pipewire
      dbus
    ] ++ lib.optionals stdenv.isDarwin [
      libiconv
      darwin.apple_sdk.frameworks.Security
      darwin.apple_sdk.frameworks.SystemConfiguration
    ] ++ lib.optionals enableTranscriber [
      libvosk
    ];
    LIBCLANG_PATH = "${llvmPackages.libclang.lib}/lib";
    BINDGEN_EXTRA_CLANG_ARGS = "-isystem ${glibc.dev}/include";
    cargoExtraArgs = if enableTranscriber
      then "--features transcriber"
      else "-p plentysound";
  } // lib.optionalAttrs enableTranscriber {
    LD_LIBRARY_PATH = lib.makeLibraryPath [ libvosk ];
  };

  cargoArtifacts = craneLib.buildDepsOnly baseArgs;
in
craneLib.buildPackage (baseArgs // {
  inherit cargoArtifacts;

  passthru = { inherit baseArgs cargoArtifacts; };
})
