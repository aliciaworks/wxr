//! What the layer will hand out, read back from its configuration and its properties.
//!
//! A layer is made in Swift, with a configuration the app writes before this session exists: the pixel
//! formats of the textures the compositor will make, whether those textures are one per eye or one array,
//! whether an eye is foveated, how many samples the app's own render context takes. The core has no word
//! for any of it - a page's session is handed the browser's choice and gets no say - so this is the
//! backend's own, beside `render_quality` and for the same reason: the app wrote it, and reading it back
//! is how the code that builds pipelines and render contexts learns what it was written.
//!
//! The two pixel formats are the ones that matter to a renderer: the colour textures it is handed and the
//! depth it must make to match. Apple says a change to the returned configuration does not affect a layer
//! that already exists, so this is the configuration the layer was made with, not one that can be edited.

use objc2_compositor_services::{
    cp_layer_renderer_configuration_get_color_format,
    cp_layer_renderer_configuration_get_color_usage,
    cp_layer_renderer_configuration_get_depth_format,
    cp_layer_renderer_configuration_get_depth_usage,
    cp_layer_renderer_configuration_get_drawable_render_context_raster_sample_count,
    cp_layer_renderer_configuration_get_drawable_render_context_stencil_format,
    cp_layer_renderer_configuration_get_foveation_enabled,
    cp_layer_renderer_configuration_get_generate_flipped_rasterization_rate_maps,
    cp_layer_renderer_configuration_get_layout,
    cp_layer_renderer_configuration_get_tracking_areas_format,
    cp_layer_renderer_configuration_get_tracking_areas_usage, cp_layer_renderer_get_configuration,
    cp_layer_renderer_get_properties, cp_layer_renderer_layout,
    cp_layer_renderer_properties_get_texture_topology,
    cp_layer_renderer_properties_get_texture_topology_count,
    cp_layer_renderer_properties_get_tracking_areas_max_value,
    cp_layer_renderer_properties_get_view_count, cp_texture_topology,
};
use objc2_metal::{MTLPixelFormat, MTLTextureUsage};

use super::*;

/// How a layer's textures are arranged across the eyes, which is `cp_layer_renderer_layout`.
///
/// The three are one texture each, one texture with the eyes side by side, and one array texture with a
/// slice per eye. The last is what this backend expects, and the others are not wrong: a renderer reads
/// each view's viewport and slice from the texture map either way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LayerLayout {
    /// One texture per view, so the eyes are separate images.
    Dedicated,
    /// One texture with the eyes side by side, each in its own viewport.
    Shared,
    /// One array texture, one slice per eye.
    Layered,
    /// A layout this backend has not learned, which a renderer has to treat as saying nothing.
    Unknown,
}

/// The configuration the layer was made with.
///
/// Every field is read from the layer rather than remembered, because the configuration is Swift's and a
/// copy here would be a second answer that could drift. The formats are Metal's own because that is what
/// the compositor makes its textures in, and `color_format` is the core's word for the colour one so a
/// caller that only needs to match a pipeline can stay in the core's vocabulary.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LayerConfiguration {
    /// The colour format of the textures the compositor hands out, in the core's terms.
    pub color_format: wxr::ColorFormat,
    /// The same colour format as Metal names it, for a caller that needs more than the core does.
    pub metal_color_format: MTLPixelFormat,
    /// What the colour textures are used for, as Metal's own flags.
    pub color_usage: MTLTextureUsage,
    /// The depth format the app's render context must make, which the layer was configured with.
    pub depth_format: MTLPixelFormat,
    /// What the depth textures are used for.
    pub depth_usage: MTLTextureUsage,
    /// The format of the tracking-areas texture, which a layer with no tracking areas leaves unused.
    pub tracking_areas_format: MTLPixelFormat,
    /// What the tracking-areas texture is used for.
    pub tracking_areas_usage: MTLTextureUsage,
    /// The stencil format of the drawable render context, `Invalid` when it takes none.
    pub stencil_format: MTLPixelFormat,
    /// How many samples the drawable render context takes, one for no multisampling.
    pub raster_sample_count: u32,
    /// How the textures are arranged across the eyes.
    pub layout: LayerLayout,
    /// Whether the compositor foveates, which is `isFoveationEnabled` in Swift.
    pub foveation: bool,
    /// Whether a flipped rate map is made for each drawable as well as the upright one.
    pub flipped_rate_maps: bool,
}

/// What the layer will hand out, which its configuration decides and its properties answer.
///
/// A configuration is a request and a property is what came of it: the same layer, asked what it will
/// actually make. A renderer that builds its pipelines before the first drawable arrives needs the view
/// count and how many array slices each texture has, because those decide the attachment and the shader
/// that reads it - and the frame cannot be asked before there is one.
#[derive(Clone, PartialEq, Debug)]
pub struct LayerProperties {
    /// How many views each drawable has, which is the number of eyes unless the layer was made otherwise.
    pub view_count: usize,
    /// The array length of each texture the compositor makes, in the order the drawables index them.
    ///
    /// One for a plain 2D texture and more for an array, which is what a layered layout hands out: the
    /// length is how many slices a drawable carries, and it is the texture's and not the view count's.
    pub textures: Vec<u64>,
    /// The largest tracking-area render value, zero when the layer has no tracking areas.
    pub tracking_areas_max_value: u16,
}

impl AppleSession {
    /// The configuration the layer was made with, read back from the layer.
    ///
    /// The answer is fixed for the session's life: Apple says a change to the returned configuration does
    /// not affect a layer that already exists, and the app's Swift code is the only thing that writes one.
    pub fn layer_configuration(&self) -> LayerConfiguration {
        // SAFETY: the layer renderer is live for as long as this session is, and the configuration is
        // Apple's to hand out for a layer that exists.
        unsafe {
            let configuration = cp_layer_renderer_get_configuration(&self.renderer);
            let metal_color_format =
                cp_layer_renderer_configuration_get_color_format(&configuration);
            LayerConfiguration {
                color_format: color_format(metal_color_format),
                metal_color_format,
                color_usage: cp_layer_renderer_configuration_get_color_usage(&configuration),
                depth_format: cp_layer_renderer_configuration_get_depth_format(&configuration),
                depth_usage: cp_layer_renderer_configuration_get_depth_usage(&configuration),
                tracking_areas_format: cp_layer_renderer_configuration_get_tracking_areas_format(
                    &configuration,
                ),
                tracking_areas_usage: cp_layer_renderer_configuration_get_tracking_areas_usage(
                    &configuration,
                ),
                stencil_format:
                    cp_layer_renderer_configuration_get_drawable_render_context_stencil_format(
                        &configuration,
                    ),
                raster_sample_count:
                    cp_layer_renderer_configuration_get_drawable_render_context_raster_sample_count(
                        &configuration,
                    ) as u32,
                layout: layout(cp_layer_renderer_configuration_get_layout(&configuration)),
                foveation: cp_layer_renderer_configuration_get_foveation_enabled(&configuration),
                flipped_rate_maps:
                    cp_layer_renderer_configuration_get_generate_flipped_rasterization_rate_maps(
                        &configuration,
                    ),
            }
        }
    }

    /// What the layer will hand out, read from the properties it derives from its configuration.
    ///
    /// The properties are a value of their own rather than a query per call: the layer makes one when it is
    /// configured, and every question below is asked of that one.
    pub fn layer_properties(&self) -> LayerProperties {
        // SAFETY: the layer renderer is live for as long as this session is, the properties are Apple's
        // to hand out for a layer that exists, and each topology is live for as long as the properties.
        unsafe {
            let properties = cp_layer_renderer_get_properties(&self.renderer);
            let count = cp_layer_renderer_properties_get_texture_topology_count(&properties);
            let mut textures = Vec::with_capacity(count);
            for index in 0..count {
                let topology =
                    cp_layer_renderer_properties_get_texture_topology(&properties, index);
                textures.push(cp_texture_topology::array_length(topology));
            }
            LayerProperties {
                view_count: cp_layer_renderer_properties_get_view_count(&properties),
                textures,
                tracking_areas_max_value: cp_layer_renderer_properties_get_tracking_areas_max_value(
                    &properties,
                ),
            }
        }
    }
}

/// The layer's layout in this backend's terms, with an unknown constant left as `Unknown`.
fn layout(layout: cp_layer_renderer_layout) -> LayerLayout {
    if layout == cp_layer_renderer_layout::dedicated {
        LayerLayout::Dedicated
    } else if layout == cp_layer_renderer_layout::shared {
        LayerLayout::Shared
    } else if layout == cp_layer_renderer_layout::layered {
        LayerLayout::Layered
    } else {
        LayerLayout::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_constant_is_its_own_layout() {
        assert_eq!(
            layout(cp_layer_renderer_layout::dedicated),
            LayerLayout::Dedicated
        );
        assert_eq!(
            layout(cp_layer_renderer_layout::shared),
            LayerLayout::Shared
        );
        assert_eq!(
            layout(cp_layer_renderer_layout::layered),
            LayerLayout::Layered
        );
    }

    #[test]
    fn a_layout_this_backend_does_not_know_is_unknown() {
        assert_eq!(layout(cp_layer_renderer_layout(3)), LayerLayout::Unknown);
    }
}
