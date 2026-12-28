{
  description = "Kokoronome development environment";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { nixpkgs, rust-overlay, ... }:
    let
      supportedSystems = [
        "aarch64-darwin"
        "x86_64-darwin"
        "aarch64-linux"
        "x86_64-linux"
      ];

      forAllSystems =
        function:
        nixpkgs.lib.genAttrs supportedSystems (
          system:
          function (
            import nixpkgs {
              inherit system;
              overlays = [ (import rust-overlay) ];
            }
          )
        );
    in
    {
      # The CLI, built from Rust source. Only the Cargo workspace is copied into
      # the build so unrelated repository changes do not rebuild it.
      packages = forAllSystems (pkgs: rec {
        kokoronome = pkgs.rustPlatform.buildRustPackage {
          pname = "kokoronome";
          inherit ((nixpkgs.lib.importTOML ./Cargo.toml).workspace.package) version;
          src = nixpkgs.lib.fileset.toSource {
            root = ./.;
            fileset = nixpkgs.lib.fileset.unions [
              ./Cargo.toml
              ./Cargo.lock
              ./crates
              # A test compares it with the public contract.
              ./docs/specs/contracts.md
            ];
          };
          cargoLock.lockFile = ./Cargo.lock;
          # The `review` tests run Git.
          nativeCheckInputs = [ pkgs.git ];
          cargoBuildFlags = [
            "--package"
            "kokoronome"
          ];
          # Test the crate that the executable is built from; `just verify` and
          # CI run the rest of the workspace tests.
          cargoTestFlags = [
            "--package"
            "kokoronome"
          ];
          meta = {
            description = "Keep Markdown design docs and the code they describe linked";
            homepage = "https://github.com/salan70/kokoronome";
            license = nixpkgs.lib.licenses.mit;
            mainProgram = "kokoronome";
          };
        };
        default = kokoronome;
      });

      devShells = forAllSystems (pkgs: {
        # `mkShellNoCC` keeps nixpkgs' C toolchain and Apple SDK variables out of
        # the shell; the Rust toolchain pinned by rust-toolchain.toml is supplied
        # explicitly and links with the host's system compiler.
        default = pkgs.mkShellNoCC {
          packages = [
            pkgs.actionlint
            pkgs.just
            pkgs.nixfmt
            # Formats Markdown, JSON, and YAML.
            pkgs.oxfmt
            pkgs.rumdl
            (pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml)
            pkgs.shellcheck
            pkgs.zizmor
          ]
          ++ pkgs.lib.optional pkgs.stdenv.isLinux pkgs.util-linux;
          # Turn on the checked-in Git hooks in a fresh clone or container. An
          # existing `core.hooksPath` or personal hook is the contributor's
          # choice and stays.
          shellHook = ''
            kokoronome_root="$(git rev-parse --show-toplevel 2>/dev/null)"
            if [ -f "$kokoronome_root/.githooks/pre-commit" ] &&
              [ -f "$kokoronome_root/crates/kokoronome/Cargo.toml" ] &&
              [ -z "$(git config core.hooksPath 2>/dev/null)" ]; then
              if [ -n "$(find -H "$(git rev-parse --git-common-dir)/hooks" \( -type f -o -type l \) ! -name '*.sample' 2>/dev/null)" ]; then
                echo "Personal Git hooks found; run 'just setup' to use .githooks instead." >&2
              else
                git config core.hooksPath .githooks || true
              fi
            fi
            unset kokoronome_root
          '';
        };
      });

      formatter = forAllSystems (pkgs: pkgs.nixfmt);
    };
}
