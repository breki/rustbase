#!/usr/bin/env bash
# Codex requires JSON on successful Stop hooks; Claude accepts silence.
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
tooling_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
bash "$tooling_root/.claude/hooks/stop-check.sh"
printf '{}\n'
