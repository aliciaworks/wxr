# The architecture debt, ranked, and the shape of picking it up

Four items were deferred while the quad-views, frame-sampler and foveation work landed, each because
the honest answer at the time was "not now". This file says what each one is, why it waited, and what
picking it up looks like - so that the day it is picked up is a decision against a written shape, not
a re-derivation. The ranking is value per unit of risk, and it moves when a real consumer moves.

## 1. Scriptable mocks - the testable track

**What it is.** `MockBackend` is flag-based (a field per capability: `quad_layers`, `quad_views`,
`foveated_rendering`, `hands`) plus two ladders (session states, visibility). Everything a consumer
can reach through those knobs is testable in CI. What it cannot express today is a *misbehaving
runtime*: a `begin` or `views` that fails with `Present`, a pose that changes on a script, an event
sequence beyond the two ladders. Consumer error-handling - retry, exit, cleanup after a failed
frame - is therefore untested against a fake, which is the one place it could be tested without a
headset.

**Why it waited.** Every feature that landed had a happy path the flags could shape, and the error
paths belonged to real runtimes. Building the script language before a consumer needed it would have
been designing against a guess.

**The first slice, pinned: failure injection.** Two knobs on `MockBackend`, each `Option<u64>` naming
a frame number counted by `begin`: `fail_begin` and `fail_views`. On the named frame, that call
answers `Error::Present` instead of its canned answer; other frames are untouched, so a test drives
fail-and-recover in one session. `end` failure is deliberately *not* in the slice: a failed `end`
leaves a real frame open and makes the next `begin` a call-order error, and that semantics wants a
consumer that needs it before it is guessed. Scripted poses and event queues come after, each when
a test asks for it - the mock's rule stays "a field per thing a test can ask for", and it is
non-exhaustive so growing it is not a version event.

## 2. Capability negotiation, front-loaded - landed

**What it is.** Extensions are chosen by `requested()` from what the runtime listed at instance
creation, and `Features` is read after a session exists. Front-loading means an app can ask what a
runtime *could* offer - quad views, foveation, hand tracking - before it picks a session mode or
builds a device.

**Why it waited.** Every backend already answers `Features` honestly post-connect, and no consumer
needed pre-connect information yet. A probe API's shape wanted a real app targeting two runtimes with
different capabilities to press against it; designing one speculatively would be the guess this
repository does not make.

**Pick-up shape.** A backend-level probe that enumerates extensions and system properties without
creating a session, answered as the same `Features` the session would report. It stays additive:
`Session::features` does not change.

**What landed.** `Backend::probe` is that additive method, with `Features::NONE` as the default so a
backend that cannot ask yet compiles unchanged. The mock shares one capability function between the
probe and the session, so the two cannot drift, and now reports `FOVEATED_RENDERING` from its flag
like the session always answered. OpenXR asks its instance's extensions and system properties at load
and reuses the cached foveation fact for the session; a provider the runtime refuses at session
creation can still leave the session with fewer bits, which the method documents. visionOS answers
ARKit provider support plus the layer's foveation, and leaves permissions and connected-controller
haptics to the session. WebXR answers `NONE`: the browser grants features only in `requestSession`,
and even `isSessionSupported` is a promise.

## 3. Loop ownership - landed

**What it is.** Two doors drive a frame: the session path (the app calls `begin`/`views`/`end`; wxr
hands over the device) and the frame sampler (the renderer owns the XR animation callback and the
WebGL context). Nothing in the vocabulary states which door owns the frame clock and the state
transitions when both are in reach.

**Why it waited.** The doors do not overlap today - the sampler is the web renderer's door, the
session path is everyone else's - so the ambiguity is theoretical until a consumer builds something
that reaches through both.

**Pick-up shape.** A rule, not an API: one door per session, chosen when the session is made, and a
paragraph in the README saying so. If a consumer ever needs both, that is the day the vocabulary
grows an owner - not before.

**What landed.** The rule is written in the README's Design section: one frame-loop owner per session,
chosen when the session is made.

## 4. Vocabulary generation

**What it is.** Generating the core vocabulary from the WebXR IDL instead of handwriting it.

**Why it waited - and it may stay waited.** The binding half of the web path is already tied to the
spec by tooling (`Tools/refresh_webxr_idl.py` regenerates, `Tools/check_webxr_sys.py` verifies names
against the IDL, and the web CI job fails when they drift). The *core* vocabulary is handwritten on
purpose: it is this repository's product, its prose is the documentation, and generation would trade
a literary API for a mechanical one at the highest churn cost of the four. This item is not dead -
the check tools are the enforcement - it is ranked last because its value is smallest and its risk
largest.

## What is not debt

The mock's bool ladder is a decision, not a mess: a field per capability, `Default` as the floor,
`#[non_exhaustive]` so growing it is not a version event. The `Unsupported` defaults are the same
decision at the trait level. Neither should be "cleaned up" into a builder or a flags struct without
a consumer that needs the change.