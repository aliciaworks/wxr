# The wgpu patches, and when each one dies

`[patch.crates-io]` points at `target/forks/*`, which `Tools/patch-deps.sh` materialises from the
crates.io releases below plus the diffs in this directory. The forks' remotes are gone, so these diffs
are the only copy of what changed; this file is what makes them reviewable without re-reading every
hunk.

Each patch names the base it was written against, and `Tools/patch-deps.sh` fetches exactly that base:
a patch and its base are one fact. Two failure modes are already loud, and neither needs a canary -
`patch-deps.sh` runs `patch -p2 -s` under `set -eu`, so a diff that no longer applies fails the job
that materialises the forks; and if `Cargo.toml`'s `wgpu` requirement ever drifts from a patched
base, cargo itself refuses the patch whose version does not satisfy the requirement. What is *not*
loud is the next person wondering why five diffs against a released crate exist. That is this file's
job. One failure mode was met and is written down here rather than fixed in the script: the
"already applied" check is a reverse dry-run, and `patch -R` against a fork that lacks a *modified*
hunk can decide the patch is "unreversed", ask whether to ignore `-R`, take the absence of a terminal
as assent and exit zero - a stale fork passes as current. Additive hunks fail that check loudly and
re-materialise correctly; if a patch carrying a modification hunk ever leaves a fork behind, remove
the fork's directory under `target/forks` and re-run the script.

Licensing: these are diffs against crates.io releases, and the upstream licenses apply to the trees
they patch - the diffs change those trees and carry no content of their own. `wgpu`, `wgpu-core`,
`wgpu-hal` and `wgpu-types` are MIT OR Apache-2.0 (Copyright the wgpu developers); `raw-window-metal`
is MIT OR Apache-2.0 (Copyright the raw-window-metal developers). The record of that, of the WebXR IDL
under the W3C Software and Document License, and of the vendored objc2 is
`THIRD-PARTY-LICENSES.md` at the repository root.

- **`wgpu-types`** (base 31.0.1) - one field, `RequestAdapterOptions::xr_compatible`. WebXR's browser
  backend keeps a flag on the adapter that `XRGPUBinding` checks and there is no way to ask for
  later; upstream has the field proposed and not landed. **Dies when** upstream wgpu carries the
  field, or when the request moves wholly to the DOM binding (`GpuRequestAdapterOptions::
  set_xr_compatible`, which wxr-webxr's `sys` already binds) and wgpu stops carrying it at all.
- **`wgpu`** (base 31.0.1) - the webgpu backend forwards that field to
  `GpuRequestAdapterOptions::set_xr_compatible(true)`; the native path carries `false` with a note
  that there is no native WebXR adapter to ask. **Dies with** `wgpu-types`: one field, three diffs.
- **`wgpu-core`** (base 31.0.1) - the native request path initialises the new field to `false`. Same
  death as above.
- **`wgpu-hal`** (base 31.0.1) - the `MTLRasterizationRate` objc2 feature and
  `Texture::set_rasterization_rate_map`, so a visionOS fixed-foveation rate map can be attached to a
  wgpu texture; plus the `MTLArgument` and `MTLGPUAddress` features its base code needs but no longer
  declares: objc2-metal 0.3.2 moved `MTLIndexType` and `MTLBuffer::gpuAddress` behind those features,
  and a lock that resolves 0.3.x to 0.3.2 fails to compile the base's Metal layer without them. The
  drift is why the patch names them: a patch and its base are one fact, and 0.3.2 is the base the
  lock resolves. It also drops the base's `unsafe` block around `MTLLogState::addLogHandler`: the
  vendored objc2 declares that method safe - it takes the handler as a `'static` function block - and
  the block was the only warning a Mac build of the dependency tree produced. wxr-apple is the only caller (`src/metal.rs`), and wxr-render already keeps the
  neutral side of this seam: `Import::target_rate_map` and the opaque `RateMap`, which is what keeps
  the Metal type out of the renderer. **Dies when** upstream wgpu-hal exposes a rate-map setter, or
  when wxr-apple sets the map on the raw `MTLTexture` handle it already holds and this patch stops
  being the way in. Setting the map on the raw `MTLTexture` handle was considered and is not
  available: Metal takes the rate map on the *render pass* - `MTLRenderPassDescriptor::setRasterizationRateMap`
  at pass begin - not on the texture, the objc2 `MTLTexture` has no rate-map property at all, and the
  render pass belongs to wgpu-hal rather than to wxr-apple. The patch sits at the only layer that can
  apply the map, which is why it stays until upstream moves.
- **`raw-window-metal`** (base 1.1.0) - build fixes that make the crate stand alone (its own
  `[workspace]`, an `alloc`-based `Box`) so the forked tree compiles it without the upstream
  workspace around it. **Dies when** the fork stops needing a standalone raw-window-metal, which is
  whenever the other four do.

## When the seam comes back

A neutral-type seam over these fields (wxr-owned enums, per-backend translation behind a cfg, a CI
build against unpatched wgpu) was considered and deferred: there are two functional fields and one
Metal call site, the renderer already owns the neutral rate-map type, and every seam piece would be
deleted at retirement anyway. It comes back if the leak sites multiply past the two above, or if
upstream adoption stalls while the patches grow - until then the patches stay small, pinned and
loudly failing, which is cheaper than indirection that outlives its reason.
