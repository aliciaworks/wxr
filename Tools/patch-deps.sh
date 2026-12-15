#!/bin/sh
# Materialises the patched dependencies under `target/forks`.
#
# The forks these patches came from had their remotes deleted, so the diffs in `patches/` are the only copy
# of what they changed: each one is applied to the crates.io release it was written against. `[patch.crates-io]`
# points at the result, which is why these unpacked trees are not checked in. objc2 is different - its
# generated crates have no release to patch - and its reviewable source lives in `vendor/objc2` instead.
#
# The versions are the base each patch was generated against, not whatever is newest: a patch and its base are
# one fact, and applying one to the other's successor is how a build starts failing on somebody else's machine.
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
dest="$here/target/forks"
home=${CARGO_HOME:-$HOME/.cargo}
# A Git Bash step inherits `CARGO_HOME` the way Windows spells it (`C:\Users\...`), which `cp` cannot
# open; the shell's `HOME` is the same directory in the spelling it can, and Cargo treats the two as one.
[ -d "$home/registry/src" ] || home=$HOME/.cargo

mkdir -p "$dest"

# One crate: unpack the release, then apply its patch.
fetch() {
	name=$1
	version=$2
	# A fork that is already the patched release is left alone: the diff is the same one, and rewriting the
	# files would make Cargo rebuild wgpu for having a newer mtime than the build that used it.
	if [ -f "$dest/$name/Cargo.toml" ] &&
		patch -p2 -s -R --dry-run -d "$dest/$name" <"$here/patches/$name.patch" >/dev/null 2>&1; then
		echo "patch-deps: $name $version (already applied)"
		return 0
	fi
	rm -rf "$dest/$name"
	cp -R "$home/registry/src"/*/"$name-$version" "$dest/$name" 2>/dev/null ||
		{
			curl -sSfL "https://static.crates.io/crates/$name/$name-$version.crate" |
				tar -xz -C "$dest"
			mv "$dest/$name-$version" "$dest/$name"
		}
	# The patches name the crate in their paths (`a/wgpu/src/...`), and the unpacked release *is* the crate,
	# so two components come off before the file inside it.
	patch -p2 -s -d "$dest/$name" <"$here/patches/$name.patch"
	echo "patch-deps: $name $version"
}

fetch wgpu 30.0.1
fetch wgpu-core 30.0.1
fetch wgpu-hal 30.0.1
fetch wgpu-types 30.0.1
fetch raw-window-metal 1.1.0
