#!/usr/bin/env bash
#
# The link contract of `wxr-apple`, checked end to end.
#
# The crate ships two kinds of artifact and an app consumes both: the Rust static
# archive (`libwxr_apple.a`, for the `wxr_apple_run` entry) and the C shim
# (`wxr_compositor_shim.c`, which resolves the `wxr_cp_*` / `wxr_ar_*` symbols the
# archive refers to and whose `simd` ABI a stable Rust `extern` cannot express). A
# static archive carries no framework load commands either, so the app must name
# every framework the import graph reaches. Nothing in `cargo` checks that: a broken
# contract shows up as a link error in an app repository, far from the change that
# caused it.
#
# So this links the way an app links - archive, shim, the frameworks `build.sh`
# names, a one-line `main` that forces `wxr_apple_run` to resolve - and fails when
# any of the three halves drift. It is the simulator target because that is the one
# an app can be built and run for without a device; the device archive resolves the
# same symbols.
#
# Usage: Tools/check_apple_link.sh
#
# Skips (exit 0, saying so) when the host has no visionOS simulator SDK or no
# `aarch64-apple-visionos-sim` target: "this machine cannot ask" is not "broken".

set -euo pipefail
cd "$(dirname "$0")/.."

RUST_TARGET="aarch64-apple-visionos-sim"
ARCHIVE="target/$RUST_TARGET/debug/libwxr_apple.a"

if ! rustup target list --installed 2>/dev/null | grep -qx "$RUST_TARGET"; then
  echo "wxr-apple link contract: skipped, no $RUST_TARGET target"
  exit 0
fi
if ! SIM_SDK="$(xcrun --sdk xrsimulator --show-sdk-path 2>/dev/null)" || [[ ! -d "$SIM_SDK" ]]; then
  echo "wxr-apple link contract: skipped, no visionOS simulator SDK"
  exit 0
fi
export DEVELOPER_DIR="${DEVELOPER_DIR:-$(xcode-select -p)}"

# The deployment target is read back out of the SDK path rather than named: which
# version is installed is a property of the selected Xcode, and naming one here is
# what made `build.sh` unrunnable on a machine whose Xcode had moved on.
XROS_VERSION="$(basename "$SIM_SDK" | sed -nE 's/^XRSimulator([0-9]+(\.[0-9]+)?)\.sdk$/\1/p')"
if [[ -z "$XROS_VERSION" ]]; then
  echo "error: cannot read an OS version out of $SIM_SDK; set WXR_SIM_SDK to a path that carries one" >&2
  exit 1
fi
TRIPLE="arm64-apple-xros${XROS_VERSION}-simulator"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

echo "==> building $ARCHIVE for $TRIPLE"
cargo build -q -p wxr-apple --target "$RUST_TARGET"

echo "==> compiling the shim"
xcrun clang -c crates/wxr-apple/wxr_compositor_shim.c \
  -isysroot "$SIM_SDK" \
  -target "$TRIPLE" \
  -O2 \
  -Wno-deprecated-declarations \
  -o "$WORK/shim.o"

# The one symbol the archive exports for an app, forced to resolve by taking its
# address. A `main` that never runs is enough: the linker is the thing under test.
cat > "$WORK/main.c" <<'EOF'
#include <stddef.h>

#include <wxr_apple.h>

int main(void) {
    return &wxr_apple_run != NULL ? 0 : 1;
}
EOF

echo "==> linking the app's half together"
xcrun clang \
  -isysroot "$SIM_SDK" \
  -target "$TRIPLE" \
  -I crates/wxr-apple/include \
  "$WORK/main.c" "$WORK/shim.o" \
  -L "target/$RUST_TARGET/debug" -lwxr_apple \
  -framework Metal \
  -framework Foundation \
  -framework CoreGraphics \
  -framework QuartzCore \
  -framework IOSurface \
  -framework CoreFoundation \
  -framework CoreVideo \
  -framework CoreMedia \
  -framework ImageIO \
  -framework GameController \
  -framework CoreHaptics \
  -framework ARKit \
  -framework UIKit \
  -framework CompositorServices \
  -lc++ \
  -lobjc \
  -o "$WORK/linkcheck"

echo "wxr-apple link contract holds: archive, shim and frameworks resolve together"