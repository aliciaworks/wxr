# Vendored dependencies

`objc2/` is the source of the `aliciaworks/objc2` fork at revision
`5830107141eb819d0df01c1ead2b43ee54637a0b`. Its remote no longer exists, so the source itself is kept here,
reviewable and searchable like the rest of the repository rather than hidden in an archive.

This is not the whole upstream repository. It is the 37-package path-dependency closure of the 16 objc2
packages named in the root `Cargo.toml`, together with the workspace manifest and its licences. The
`docs`, `examples/app` and `generated/Dispatch` targets are present because crate-local symlinks point
at them; those links have been resolved to ordinary files and directories so this tree is self-contained.
Test-only crates, the header translator and generated Apple frameworks outside that closure are omitted.

The workspace manifest matters: framework crates inherit `version.workspace`, `edition.workspace` and
shared dependencies from it. The root workspace explicitly excludes `vendor/objc2` so those fields are
inherited from this manifest rather than wxr's.

Refresh it from a local fork checkout that already contains the generation output with
`Tools/refresh_apple_generation.sh <fork-checkout>`. Give a second, temporary path to generate a candidate
without replacing this tree; the helper prints the `diff -qr` command for the comparison and the revision to
record above and in the root `Cargo.toml`. It reads the 16 direct packages from the patch table, asks Cargo
for their path-dependency closure and resolves the symlinks, with no download, commit or push. Finish with
`Tools/gates.sh`.

Unlike the patched wgpu releases under `target/forks`, this tree is checked in and needs no bootstrap step.
The 500-line source rule does not scan third-party vendored code; it remains in force for every first-party
Rust source file.
