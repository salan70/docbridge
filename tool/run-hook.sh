#!/usr/bin/env bash
set -euo pipefail

# Git supplies a temporary index for partial commits. Only content-check
# reads that index. Keep Git's environment out of other checks (issue #175).
unset GIT_DIR GIT_WORK_TREE GIT_PREFIX GIT_COMMON_DIR
if [[ "$1" != content-check ]]; then
  unset GIT_INDEX_FILE
fi

if [[ -z "${IN_NIX_SHELL:-}" ]] || ! command -v just >/dev/null ||
  ! command -v cargo >/dev/null || ! command -v rustfmt >/dev/null ||
  ! command -v oxfmt >/dev/null || ! command -v nixfmt >/dev/null; then
  exec nix develop -c just "$@"
fi
exec just "$@"
