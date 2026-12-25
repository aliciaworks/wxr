# Contributing

## Before the first build

`[patch.crates-io]` points at `target/forks/*`, which is not checked in: run
`bash Tools/patch-deps.sh` once per checkout. It materialises the five patched wgpu crates from the
crates.io bases the script names. A patch and its base are one fact - bumping wgpu means rebasing
`patches/` onto the new release, not editing the version line alone - and `patches/README.md` records
what each patch carries, why it exists and when it dies.

## The loop

```sh
bash Tools/gates.sh
```

runs what this host can actually verify: formatting, the generated-binding and file checks, the unit
tests, clippy with warnings as errors, rustdoc, and on a Mac the visionOS build and the simulator
application link. Tests that need an OpenXR runtime or a browser say when they skip rather than
pretending to have run; CI runs the same gates plus the matrix a workstation cannot - the browser
job, the arm targets, the OpenXR runtime job, the published-API check.

## Where things are decided

- `patches/README.md` - the wgpu fork: what each patch carries, its base, its retirement condition.
- `crates/wxr/src/session/vocabulary.rs` - the shared vocabulary; backends translate into it and
  nothing leaks back out of it.
- `crates/wxr-webxr/src/sys/` - the generated WebXR bindings; regenerate rather than hand-edit.
- `Tools/frame-sampler/` and `crates/wxr-webxr-smoke/` - the two executable specs of the web path:
  the renderer-owned loop contract and the loop-owning contract. A change to either side's shape
  should land with a change to the spec that names it.

## Writing and commits

Comments explain why, in whole sentences, the way the rest of the tree reads; a comment that restates
the line beside it is deleted rather than kept. There is no style guide beyond that and clippy with
`-D warnings` is the gate.

Commits follow the Linux kernel's habit: a subject of `subsystem: what the change does` in the
imperative and lowercase, no longer than about seventy-two characters, and a body wrapped near
seventy-five that says why the change exists and what it refuses to do - not what the diff already
shows. A commit that mixes a feature with an unrelated cleanup is two commits.

A new capability lands in the vocabulary with a default that answers `Unsupported`, an implementation
in each backend whose platform has it, and a mock answer - the three agreeing is what makes the
feature done.
