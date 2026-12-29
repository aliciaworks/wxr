// The one C ABI an app's entry crosses into, declared for anyone but Swift.
//
// A visionOS app is Swift up to the point where the compositor hands it a layer
// renderer, and that handover is where Rust is entered. Swift reaches the symbol
// with `@_silgen_name`; this header is the same contract for C, C++ and any other
// consumer that would rather not name a silgen. The archive it belongs to
// (`libwxr_apple.a`) also refers to the `wxr_cp_*` / `wxr_ar_*` symbols in
// `wxr_compositor_shim.c`, so an app that links the archive must compile that file
// too - `apps/visionos/build.sh` is the worked example, and
// `Tools/check_apple_link.sh` is the check that the two halves resolve together.

#ifndef WXR_APPLE_H
#define WXR_APPLE_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// Run immersive frames until the immersive space closes.
///
/// `layer_renderer` must be a live `cp_layer_renderer_t`: the pointer handed over
/// for a `CompositorServices.LayerRenderer` while the immersive space is up. It is
/// retained for the duration of the call and released on the way out, so the app
/// keeps its own reference for as long as it needs one.
///
/// The call blocks until the space ends - it *is* the render loop - and returns 0
/// on success or 1 on error. A failure is logged rather than thrown, because there
/// is no Swift error on the other side to catch it.
int32_t wxr_apple_run(void *layer_renderer);

#ifdef __cplusplus
}
#endif

#endif /* WXR_APPLE_H */