{ lib
, rustPlatform
, fetchFromGitHub
, pkg-config
, openssl
}:

rustPlatform.buildRustPackage rec {
  pname = "cargo-vendor-filterer";
  version = "0.5.14";

  src = fetchFromGitHub {
    owner = "coreos";
    repo = "cargo-vendor-filterer";
    rev = "v${version}";
    hash = "sha256-FgJzWcMaiUH20zrP/Ei4xbpcqmvGaa5TzKzjt5f7xu8=";
  };

  cargoHash = "sha256-WLJSnGP7YoGGX9JoPjVPqSaJ8tJnYFEdX7RxryyC/6M=";

  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ openssl ];

  # Speed up build by skipping tests and docs
  doCheck = false;
  doInstallCheck = false;

  meta = with lib; {
    description = "Cargo plugin to filter vendored dependencies";
    homepage = "https://github.com/coreos/cargo-vendor-filterer";
    license = licenses.asl20;
    maintainers = [ ];
    mainProgram = "cargo-vendor-filterer";
  };
}
