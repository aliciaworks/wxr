#!/bin/sh
# Materialises the patched dependencies under `target/forks`.
#
# The forks these patches came from had their remotes deleted, so the diff in `patches/` is the only copy of
# what they changed: each one is applied to the crates.io release it was written against. `[patch.crates-io]`
# in the workspace manifest points at the result, which is why nothing here is checked in.
#
# The versions are the base each patch was generated against, not whatever is newest: a patch and its base are
# one fact, and applying one to the other's successor is how a build starts failing on somebody else's machine.
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
dest="$here/target/forks"
home=${CARGO_HOME:-$HOME/.cargo}

mkdir -p "$dest"

# One crate: unpack the release, then apply its patch.
fetch() {
	name=$1
	version=$2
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
