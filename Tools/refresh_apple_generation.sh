#!/usr/bin/env bash
#
# Refresh the vendored visionOS bindings from a local objc2 fork checkout.
#
# The checkout must already contain the generation output: a run rewrites each generated crate's manifest
# as well as its sources, so `framework-crates` and `generated` belong to one tree and are read together.
# The old form of this script downloaded a run, pushed the fork and pinned a git revision. The fork's remote
# no longer exists, and pushing is not a dependency update's job anyway: what wxr builds is the reviewable
# source in `vendor/objc2`.
#
# Usage: Tools/refresh_apple_generation.sh <fork-checkout> [destination]
#
# The destination defaults to `vendor/objc2`. Give a temporary directory instead to inspect the new tree
# before replacing it; the Python helper prints the matching `diff -qr` command and the revision to record.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ $# -lt 1 || $# -gt 2 ]]; then
  echo "usage: Tools/refresh_apple_generation.sh <fork-checkout> [destination]" >&2
  exit 64
fi

exec python3 "${ROOT}/Tools/vendor_objc2.py" "$@"