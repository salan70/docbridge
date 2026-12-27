#!/usr/bin/env bash
set -euo pipefail

# Git supplies a temporary index for partial commits. Only content-check
# reads that index. Keep Git's environment out of other checks (issue #175).
unset GIT_DIR GIT_WORK_TREE GIT_PREFIX GIT_COMMON_DIR
if [[ "$1" != content-check ]]; then
  unset GIT_INDEX_FILE
fi

stale_shell() {
  local tool
  [[ -n "${IN_NIX_SHELL:-}" ]] || return 0
  for tool in just cargo rustfmt oxfmt nixfmt; do
    command -v "$tool" >/dev/null || return 0
  done
  return 1
}

# Without Nix, the tools come from the contributor's own PATH.
if command -v nix >/dev/null && stale_shell; then
  exec nix develop -c just "$@"
fi
exec just "$@"
