# Gaze-driven foveation: what is pinned, and what is not

`XR_VARJO_foveated_rendering` is the runtime's own foveation: the blur follows
the wearer's eyes per the runtime's settings, and the app's `set_foveation`
request is not in the loop. The semantics pinned here come from the extension's
own consumers - Blender's XR ghost session, tested on Varjo XR-3 hardware - not
from guesswork, and this file says which half has landed and which has not.

## What has landed

- The capability: `Features::FOVEATED_RENDERING` and
  `Session::foveated_rendering`, answered by the OpenXR backend from
  `XrSystemFoveatedRenderingPropertiesVARJO` chained to `xrGetSystemProperties`
  once at creation - "this runtime can" is a fact at the one moment the system
  properties are asked, not a hope per call.
- The per-frame read: `Session::foveated_rendering_active`, answered from the
  `COMBINED_EYE_VARJO` reference space the extension adds: created once where
  the system foveates, located against the view space at the frame's predicted
  time, an orientation that is tracked is a runtime following the wearer's eyes
  - and therefore foveating. That is the reading the extension's consumers take,
  and not one of its chains: the chains are requests, below.
- The mock answers both behind one flag, and says so: a mock's runtime tracks
  the eyes whenever it foveates, because there is no gaze here to lapse.

## The chains are requests, not readings

The extension's two chained structures are input the app sets to ask for
foveated answers, not how an app learns what the runtime is doing:

- `XrFoveatedViewConfigurationViewVARJO`, chained to the view configuration
  enumeration with the flag set, asks for the foveated views' recommended image
  rectangles - the larger rectangles a foveated runtime draws at. A consumer
  sizes its swapchains from the max of the two, so the picture fits either way.
- `XrViewLocateFoveatedRenderingVARJO`, chained to `xrLocateViews` with the flag
  set, asks for foveated field of view - the runtime must return the foveated
  FoV when it is asked.

A wxr that wanted foveated views - swapchains sized from the foveated
rectangles, views carrying the foveated FoV - would chain both, and that
request half is not landed: it changes what a frame's swapchains and views are,
which is a decision for a day a Varjo runtime can verify it against. The
vocabulary will grow with the request when that day comes, not before.

## Verification, honestly

Monado does not carry the extension, so no CI job can run this path; the openxr
job compiles it and the mock shapes the answers. The semantics are pinned from
a consumer verified on real hardware, which is the most this repository can do
without one - and the capability answers are opt-in reads, so no session that
never asks depends on a guess.