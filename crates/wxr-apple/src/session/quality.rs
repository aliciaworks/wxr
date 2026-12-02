//! The render level the compositor is at, and the ceiling the layer allows.
//!
//! `wxr::Session::set_render_quality` is a request: the compositor eases towards it over some seconds rather
//! than snapping, and the layer's configuration caps it at a resolution budget the app chose in Swift when it
//! made the immersive space. Neither number is in the core - WebXR has no such knob at all - so reading them
//! back is this backend's own business, beside the request that sets one.

use objc2_compositor_services::{
    cp_layer_renderer_configuration_get_max_render_quality, cp_layer_renderer_get_configuration,
    cp_layer_renderer_get_render_quality,
};

use super::AppleSession;

/// How much of the display's resolution the compositor is rendering, and the most it was allowed to.
///
/// Both are shares of the full resolution, from `0` (the least the display supports) to `1` (the most).
/// `level` is what is being drawn now, which can differ from the last request while the compositor eases;
/// `maximum` is the ceiling the layer's configuration set, which a request cannot exceed however long it
/// waits.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RenderQuality {
    /// What the compositor is drawing at now, from `0` to `1`.
    pub level: f32,
    /// The highest level the layer's configuration allowed, from `0` to `1`.
    pub maximum: f32,
}

impl AppleSession {
    /// The render level in force and the ceiling it is held under, which `set_render_quality` cannot say.
    ///
    /// The level is live and the ceiling is the configuration's - Apple says changes to the returned
    /// configuration do not affect a layer that already exists, so the ceiling is the one the layer was
    /// made with. A caller that sets a level above `maximum` is asking for the ceiling, since the compositor
    /// clamps rather than fails.
    pub fn render_quality(&self) -> RenderQuality {
        // SAFETY: the layer renderer is live for as long as this session is, and the configuration is
        // Apple's to hand out for a layer that exists.
        let maximum = unsafe {
            cp_layer_renderer_configuration_get_max_render_quality(
                &cp_layer_renderer_get_configuration(&self.renderer),
            )
        };
        // SAFETY: as above. This reads the level currently in force, which the compositor eases.
        let level = unsafe { cp_layer_renderer_get_render_quality(&self.renderer) };
        RenderQuality { level, maximum }
    }
}
