//! How many pixels a layer should have, which is `XR_META_recommended_layer_resolution`.
//!
//! A layer is a rectangle the app decides the pixel count of, and the right count is a question about the
//! display rather than about the app: the same 512-pixel panel is sharp a metre away and mush at arm's length,
//! and a headset whose optics are denser wants more of them for the same angle. The runtime knows the optics
//! and the layer's size and place, so this extension is the one call that asks it.
//!
//! **Nothing here resizes anything.** The answer is a suggestion read from the layer as it stands - its space,
//! its pose, its physical size, its current pixel extent and the frame's predicted display time - and the app
//! still decides what to allocate. That is deliberate: a backend that resized a swapchain on its own would be
//! changing the image the renderer is drawing into between frames, and the core's model is that an image is
//! the app's to make.
//!
//! **`is_valid` is the runtime's own answer.** The extension returns a structure with a flag, and a runtime
//! can have no recommendation for a particular layer - the specification names the cube, whose six faces are
//! one image and whose size is not a single angular measure. That is `None` and not an error; the call
//! failing is the extension or the session being wrong.
//!
//! **Why not a `Session` method.** WebXR has no per-layer recommendation at all, and visionOS's compositor
//! sizes the drawable it hands over rather than asking the app to choose - so a core method would be a
//! question two of the three backends answer with the default. It stays inherent, beside `eye_gazes` and the
//! other capabilities only OpenXR's extensions report.

use super::submit::built;
use super::*;

impl OpenXrSession {
    /// The pixel size this runtime recommends for `layer`, in the frame that is in progress.
    ///
    /// The layer's space, pose, physical size and present pixel extent are what the runtime reads, together
    /// with the frame's predicted display time - so this is meaningful after [`wxr::Session::begin`] and
    /// before the frame is ended, and not before either. The answer covers the whole layer image, which for
    /// the four shapes here is one picture per eye or, for a cube, six faces.
    ///
    /// It is a suggestion and nothing is resized: the app chooses whether to make its target that size, and
    /// one that cannot afford it keeps the size it has. `Ok(None)` is the runtime saying it has no
    /// recommendation for this layer, which is not a failure - a cube is the specification's own example.
    ///
    /// `Unsupported` when the instance was not made with `XR_META_recommended_layer_resolution`, and when
    /// `layer` is not one this session has: a handle from another session, or one already released.
    pub fn recommended_layer_resolution(
        &self,
        layer: wxr::Layer,
    ) -> Result<Option<wxr::Extent2d>, wxr::Error> {
        let table = self
            .instance
            .exts()
            .meta_recommended_layer_resolution
            .as_ref()
            .ok_or_else(|| wxr::Error::Unsupported("recommended layer resolution".into()))?;
        let Some(slot) = self
            .layers
            .get(layer.id() as usize)
            .and_then(Option::as_ref)
        else {
            return Err(wxr::Error::Unsupported("no such layer".into()));
        };
        // A layer whose space left the table is not one this session can describe to the runtime, and the
        // same `Unsupported` the release above answers is the honest one to give.
        let Some(built) = built(&self.spaces, slot) else {
            return Err(wxr::Error::Unsupported("no such layer".into()));
        };
        let info = openxr_sys::RecommendedLayerResolutionGetInfoMETA {
            ty: openxr_sys::RecommendedLayerResolutionGetInfoMETA::TYPE,
            next: std::ptr::null(),
            layer: built.header(),
            predicted_display_time: self.predicted,
        };
        let mut resolution = openxr_sys::RecommendedLayerResolutionMETA::out(std::ptr::null_mut());
        // SAFETY: the session is live for this borrow, the info is a fully built input structure whose
        // `layer` points at `built` - alive until this call returns - and the out-parameter is the structure
        // the call fills. The runtime reads the layer and the time and writes the size and the flag.
        let result = unsafe {
            (table.get_recommended_layer_resolution)(
                self.session.as_raw(),
                &info,
                resolution.as_mut_ptr(),
            )
        };
        if result != openxr_sys::Result::SUCCESS {
            return Err(wxr::Error::Rejected(
                format!("recommending a layer size: {result:?}").into(),
            ));
        }
        // SAFETY: success is the runtime's promise that it filled the structure it was given.
        Ok(recommended(&unsafe { resolution.assume_init() }))
    }
}

/// What the runtime recommends, or `None` when it stands behind no size.
///
/// The flag is the runtime's; a size it marks invalid is not a size at all, so it is dropped rather than
/// passed on as a number the app should draw at. A valid answer is a positive pixel count, and the clamp
/// below keeps a runtime that contradicts itself from wrapping into a huge extent.
fn recommended(resolution: &openxr_sys::RecommendedLayerResolutionMETA) -> Option<wxr::Extent2d> {
    let valid: bool = resolution.is_valid.into();
    if !valid {
        return None;
    }
    let dimensions = resolution.recommended_image_dimensions;
    Some(wxr::Extent2d::new(
        dimensions.width.max(0) as u32,
        dimensions.height.max(0) as u32,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A resolution structure with the two fields the helper reads filled in.
    fn resolution(
        valid: bool,
        width: i32,
        height: i32,
    ) -> openxr_sys::RecommendedLayerResolutionMETA {
        openxr_sys::RecommendedLayerResolutionMETA {
            ty: openxr_sys::RecommendedLayerResolutionMETA::TYPE,
            next: std::ptr::null_mut(),
            recommended_image_dimensions: openxr_sys::Extent2Di { width, height },
            is_valid: valid.into(),
        }
    }

    /// A valid recommendation is the pixel count it names.
    #[test]
    fn a_valid_recommendation_is_the_extent() {
        assert_eq!(
            recommended(&resolution(true, 2048, 1024)),
            Some(wxr::Extent2d::new(2048, 1024))
        );
    }

    /// An invalid one is no answer rather than a zero or a stale size.
    #[test]
    fn an_invalid_recommendation_is_none() {
        assert_eq!(recommended(&resolution(false, 1920, 1080)), None);
    }

    /// A runtime that contradicts its own flag does not produce a wrapped extent.
    #[test]
    fn a_negative_extent_does_not_wrap() {
        assert_eq!(
            recommended(&resolution(true, -4, 7)),
            Some(wxr::Extent2d::new(0, 7))
        );
    }
}
