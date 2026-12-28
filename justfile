set shell := ["bash", "-eu", "-o", "pipefail", "-c"]

# Build output for every Cargo recipe, outside the repository's managed paths.
target_dir := ".tmp/rust-vnext"

default:
    just --list

# Configure the Git hooks.
setup:
    just install-git-hooks

# Print the contributor toolchain versions.
doctor:
    rustc --version
    cargo --version
    just --version
    git --version

# Run every formatter in write mode. This is always an explicit operation.
format:
    cargo fmt --all
    oxfmt .
    nixfmt flake.nix

# Every tracked shell source, NUL-separated: `*.sh` plus the extension-less Git hooks.
[private]
shell-sources:
    @git ls-files -z '*.sh' '.githooks/*'

# Check formatting without modifying the worktree.
format-check: format-check-rust format-check-ox format-check-nix

format-check-rust:
    cargo fmt --all -- --check

# Markdown, JSON, and YAML.
format-check-ox:
    oxfmt --check .

format-check-nix:
    nixfmt --check flake.nix

# Run every linter over the whole repository.
lint: lint-rust lint-markdown lint-shell lint-actions

lint-rust:
    cargo clippy --workspace --locked --target-dir {{ target_dir }} --all-targets -- -D warnings

lint-markdown:
    rumdl check .

lint-shell:
    just shell-sources | xargs -0 shellcheck --severity=style

# zizmor rejects high-severity risks, such as an action without a pinned commit or `pull_request_target`.
lint-actions:
    actionlint
    zizmor --offline --quiet --min-severity high .

# Cargo may need root privileges to write build output in a mounted checkout.
test_runner := 'target."cfg(unix)".runner = "setpriv --bounding-set=-dac_override,-dac_read_search"'
test_options := if `uname -s` + ":" + `id -u` == "Linux:0" { "--config " + quote(test_runner) } else { "" }

test:
    cargo test {{ test_options }} --workspace --locked --target-dir {{ target_dir }}

# Validate this repository's own links with the CLI built from this checkout.
validate:
    cargo run --quiet --package kokoronome --locked --target-dir {{ target_dir }} -- validate

# List the code files and Markdown regions of this repository that no link covers.
unlinked:
    cargo run --quiet --package kokoronome --locked --target-dir {{ target_dir }} -- unlinked

# Show direct links of the given selectors (every link without one); flags such as `--include-content` pass through.
[positional-arguments]
links *ARGS:
    cargo run --quiet --package kokoronome --locked --target-dir {{ target_dir }} -- links "$@"

# Check that the skill checked in under `.agents/` matches what `init` emits.
# Checkout-only: the Nix package build excludes `.agents/`, so this is not a
# `cargo test`.
skill-check:
    cargo build --quiet --package kokoronome --locked --target-dir {{ target_dir }}
    cargo run --quiet --locked -p xtask --target-dir {{ target_dir }} -- skill-check {{ target_dir }}/debug/kokoronome

# Check the Git index for credentials and unresolved merge conflicts.
content-check:
    @cargo run --quiet --locked -p xtask --target-dir {{ target_dir }} -- content-check

# Offline, read-only gate that CI runs.
verify: content-check format-check lint test validate skill-check hook-test

hook-test:
    bash tool/test-pre-commit.sh

# Test the agent hooks. Not part of `verify`, because it needs python3; CI runs it.
agent-check:
    PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tool/hooks

# Check Cargo.lock against the RustSec advisories. Needs network access.
audit:
    nix shell --inputs-from . nixpkgs#cargo-audit -c cargo-audit audit

# Print whether an agent may merge a commit, with the command from `main`; see docs/contributing/merging.md.
merge-class HEAD:
    #!/usr/bin/env bash
    set -euo pipefail
    git fetch --quiet origin main
    head="$(git rev-parse --verify --end-of-options {{ quote(HEAD + '^{commit}') }})"
    main="$(mktemp -d)"
    trap 'git worktree remove --force "$main"' EXIT
    git worktree add --quiet --detach "$main" origin/main
    cd "$main"
    cargo run --quiet --locked -p xtask --target-dir {{ quote(justfile_directory() / target_dir / "merge-class") }} -- merge-class origin/main "$head"

# Check a commit message file, as the commit-msg hook does.
[private]
commit-message FILE:
    @cargo run --quiet --locked -p xtask --target-dir {{ target_dir }} -- commit-message {{ quote(FILE) }}

# Build the release binary for this machine.
build:
    cargo build --package kokoronome --release --locked --target-dir {{ target_dir }}

# Prepare a release pull request: set the workspace version and roll CHANGELOG
# [Unreleased] into `## [VERSION] - <today, UTC>`.
release VERSION:
    cargo run --quiet --locked -p xtask --target-dir {{ target_dir }} -- release {{ VERSION }} "$(date -u +%F)"

flake-check:
    nix flake check

install-git-hooks:
    git config core.hooksPath .githooks
