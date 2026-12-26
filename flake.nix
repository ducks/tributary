{
  description = "Tributary terminal River client";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      python = pkgs.python3.withPackages (p: [ p.pyte ]);
      pkg = pkgs.rustPlatform.buildRustPackage {
        pname = "tributary";
        version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version;
        src = pkgs.lib.fileset.toSource {
          root = ./.;
          fileset = pkgs.lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./src ./tests/screens ./theme.toml.example ];
        };
        cargoLock.lockFile = ./Cargo.lock;
        # Keep tmpfs use low. Only the executable is installed.
        installPhase = "install -Dm755 target/${pkgs.stdenv.hostPlatform.rust.rustcTarget}/release/tributary $out/bin/tributary";
        cargoDepsHook = ''
          cargoVendorDir=../cargo-vendor-dir
          ln -s "$cargoDeps" "$sourceRoot/$cargoVendorDir"
        '';
        meta.mainProgram = "tributary";
      };
    in {
      packages.${system}.default = pkg;
      checks.${system}.default = pkg;
      apps.${system}.default = { type = "app"; program = "${pkg}/bin/tributary"; };
      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [ cargo rustc rustfmt clippy gnumake python ];
      };
    };
}
