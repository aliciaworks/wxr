#!/bin/sh
# Install the checks that answer in a couple of seconds as a pre-commit hook.
#
# The full verification is `Tools/gates.sh`, which is what CI runs and what a change is expected to pass
# before it is pushed. A hook that ran clippy and the test suite would be one people turn off, so this one
# is only the checks whose whole answer is cheap: formatting, the README's file paths, and the provenance
# headers. Everything else is a command run on purpose.
#
# Hooks live in the common git directory, so this works from a worktree too and installs one hook for the
# repository rather than one per checkout.

set -eu

cd "$(git rev-parse --show-toplevel)"
hooks=$(git rev-parse --git-path hooks)
mkdir -p "$hooks"

cat >"$hooks/pre-commit" <<'WXR_HOOK'
#!/bin/sh
# Installed by Tools/install-hooks.sh - edit that script, not this file.

set -eu
cd "$(git rev-parse --show-toplevel)"

cargo fmt --all --check
python3 Tools/check_readme_paths.py
python3 Tools/check_provenance.py
WXR_HOOK

chmod +x "$hooks/pre-commit"
echo "installed $hooks/pre-commit"
