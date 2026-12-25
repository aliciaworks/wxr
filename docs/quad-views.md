# Quad views: what is pinned, and what the render half owes

`XR_VARJO_quad_views` - promoted into OpenXR 1.1 as the
`PRIMARY_STEREO_WITH_FOVEATED_INSET` view configuration - renders each eye
twice: an outer view over the whole field of view, and an inner view over a
smaller, higher-resolution region inside it, the foveated part. The
runtime's order is fixed and the specification guarantees two things about
it: the inner view's field of view lies entirely inside the outer one's, and
each eye's pair shares a pose when views are located. This file pins the
decisions the render half inherits, so the next change is mechanical rather
than a second guess.

## What has landed

- The configuration: `Features::QUAD_VIEWS`, `wxr::QuadView` (eye, foveated,
  recommended image size) and `Session::quad_views`, which for the OpenXR
  backend enumerates `PRIMARY_STEREO_WITH_FOVEATED_INSET` and answers
  `Unsupported` where the runtime does not list `XR_VARJO_quad_views`.
- The located half: `wxr::QuadViewFrame` (eye, foveated, pose, fov) and
  `Session::quad_views_frame`, which locates with the quad configuration and
  answers the four views in the configuration's order. It carries no image on
  purpose: which image a quad view draws into is the swapchain's answer.
- The mock answers both behind a `quad_views` flag, in the fixed order, so a
  test can check order and flags without a runtime.

The backend half of the render has since landed: `set_quad_views` makes the four
swapchains on grant, `begin` acquires one image from each, `views` locates the
four in the quad configuration with each naming its own image at layer zero, and
`end` submits a projection layer of four views - with the mock answering the same
shape behind its flag. What has *not* landed is the renderer's side of it: see
the constraint below.

## The render half, pinned

**Opt-in, and off by default.** A stereo session is untouched by any of this:
the quad path is a new request - `Session::set_quad_views(true)` - that a
session answers `Unsupported` for when the runtime lacks the extension, and
that changes nothing until it is made. The default stays the two-view frame
every existing caller draws, so a runtime with the extension and an app that
never asks behave exactly as they did before this existed.

**One swapchain per quad view, four of them.** OpenXR hands over one image per
swapchain per frame, and a quad-views frame is four views, so four views need
four swapchains - each sized from its configuration view's recommended image
rectangle, which is what the outer and inner regions' different densities
mean. They are made when the request is granted, while the session exists and
before a frame begins, and released with the session like the stereo swapchain
is.

**The frame carries four views.** With the request granted, `begin` acquires
one image from each of the four swapchains, `views` locates with
`PRIMARY_STEREO_WITH_FOVEATED_INSET`, and `Frame::views` holds the four in the
configuration's order - outer left and right first, then the inner pair -
each naming its own swapchain's image at array layer zero. `QuadViewFrame`
remains the located half on its own; the frame's views are the same four with
their images attached.

**The projection layer carries four views.** One
`XrViewProjectionLayer` per quad view, each pointing at its own swapchain's
sub-image, all in the space the views were located in. A frame whose locate
answered anything other than four valid views submits no projection layer,
which is what a frame with no views already does.

**The image model is the constraint the render half inherits.** A stereo frame
names one image and separates the eyes by array layer: `Session::image` answers
for index zero only, `image_count` is one, and a view's `layer` is its eye. Four
quad views of differing sizes cannot share one image's layers, so the quad path
needs four swapchains and a frame whose images are the four acquired handles -
and the mock's single-image model has to grow with it or the mock will lie about
what a quad frame carries.

**Verification, honestly.** Monado does not carry the extension, so no CI job
can run this path; the openxr job compiles it and the mock tests its shape.
Real verification is a Varjo or Quest runtime by hand, and until that happens
the request is opt-in so no stereo session anywhere depends on a guess.

## The constraint the renderer has not yet grown

`wxr-render` draws a frame from one `ImageMeta` - one extent and one layer count
for the whole frame - and imports every view's image with it. A stereo frame fits
that shape: two array layers of one image. A quad frame does not: its four images
have four rectangles that differ, and the backend's honest single answer (the
outer rectangle, one layer) misreports the inner ones' size. Until `ImageMeta`
grows per-view extents - or the renderer asks the session per view - a quad frame
compiles, submits and mocks correctly, but `wxr-render` should not be pointed at
one. This is the next piece of the render half, and it is in `wxr-render` rather
than in the backends.

## What the frame's views do not carry yet

`wxr::View` has an eye and an fov but no marker for outer versus inner; the
order and the `quad_views` configuration say it. If a caller wants it on the
view itself rather than by position, that is a vocabulary addition for later -
adding it now would change a type every backend fills.
