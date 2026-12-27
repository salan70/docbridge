#!/usr/bin/env bash
set -euo pipefail

bin="$(mktemp -d)"
trap 'rm -rf "$bin"' EXIT
for tool in git env cargo oxfmt nixfmt rustfmt; do
  ln -s "$(command -v "$tool")" "$bin/$tool"
done
printf '%s\n' '#!/bin/sh' 'echo "nix $*"' > "$bin/nix"
chmod +x "$bin/nix"

run_hook() {
  IN_NIX_SHELL=impure PATH="$bin" "$BASH" .githooks/pre-commit
}

output="$(run_hook)"
[[ "$output" == *"nix develop -c just content-check"* ]]
[[ "$output" == *"nix develop -c just format-check validate" ]]
output="$(IN_NIX_SHELL=impure PATH="$bin" "$BASH" .githooks/commit-msg "test message")"
[[ "$output" == "nix develop -c just commit-message test message" ]]

printf '%s\n' '#!/bin/sh' 'exit 42' > "$bin/just"
chmod +x "$bin/just"
status=0
run_hook || status=$?
[[ "$status" == 42 ]]

mv "$bin/rustfmt" "$bin/hidden"
output="$(run_hook)"
[[ "$output" == *"nix develop -c just format-check validate" ]]

# Without Nix, both hooks run the tools on PATH even outside the shell.
mv "$bin/hidden" "$bin/rustfmt"
rm "$bin/nix"
printf '%s\n' '#!/bin/sh' 'echo "plain just $*"' > "$bin/just"
output="$(IN_NIX_SHELL='' PATH="$bin" "$BASH" .githooks/pre-commit)"
[[ "$output" == *"plain just format-check validate" ]]
