//! The backend handle: what the app makes from the layer renderer, and what it hands to a session.
//!
//! The layer is made by the app, in Swift, and the renderer it hands to Rust is everything this backend
//! starts from. This file is the small surface around it - the queue to draw on, the device wgpu adopts, and
//! the choices that have to be made before a session exists, such as the resource group whose reference
//! images ARKit should track. The session itself is the module above.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_compositor_services::cp_layer_renderer_t;
use objc2_metal::MTLDevice;

use crate::arkit::FieldOfView;

use super::AppleSession;
use super::features::foveation;

/// The layer renderer, which is everything a session is made from.
///
/// The layer is made by the app, in Swift: an immersive space presented with `CompositorLayer` hands the
/// renderer to a closure, and the closure is where Rust is entered. That is three lines of Swift that
/// belong to the app rather than a shim this backend needs - there is nothing to translate in them.
pub struct AppleBackend {
    renderer: Retained<cp_layer_renderer_t>,
    /// The resource group whose reference images the session should track, when the app named one.
    image_group: Option<String>,
    /// The reference objects the session should load, by the names the app shipped them under.
    objects: Vec<String>,
    /// Whether those reference objects ask for the display's rate instead of object tracking's own.
    high_frame_rate_objects: bool,
    /// Whether the session should ask for the camera stream.
    camera: bool,
    /// The region of the display the app promises it will show, when it promises one.
    field_of_view: Option<FieldOfView>,
}

impl AppleBackend {
    /// Wrap the layer renderer the app's `CompositorLayer` closure received.
    ///
    /// The backend retains the layer, and starts with no reference images, objects, camera stream or
    /// promised field of view; those are enabled by the builder methods that follow.
    pub fn new(renderer: Retained<cp_layer_renderer_t>) -> Self {
        Self {
            renderer,
            image_group: None,
            objects: Vec::new(),
            high_frame_rate_objects: false,
            camera: false,
            field_of_view: None,
        }
    }

    /// Track the reference images in a resource group, by the name the app gave the group.
    ///
    /// This is a choice made before the session exists because ARKit's providers are named in the
    /// configuration the session runs with: a provider added afterwards is not one the session was started
    /// with. The group is loaded from the main bundle; an app that ships its images in a framework of its
    /// own needs a call this builder does not make.
    ///
    /// A session without this tracks no images, which is the default because there is no group name this
    /// backend could guess.
    pub fn with_reference_images(mut self, group: impl Into<String>) -> Self {
        self.image_group = Some(group.into());
        self
    }

    /// Track the reference objects the app ships, by the names each was loaded under.
    ///
    /// An object is a scan rather than a picture: there is no resource group to name and no authored size to
    /// lean on, so every name is a load of its own. The loads are asynchronous, and the provider is made on
    /// the first query after the last of them answers - see `arkit::object`.
    ///
    /// A name that does not load is logged and left out; a session without this tracks no objects, which is
    /// the default because there is no object this backend could guess.
    pub fn with_reference_objects<I, S>(mut self, objects: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.objects = objects.into_iter().map(Into::into).collect();
        self
    }

    /// Track the reference objects at the display's rate, which is visionOS 27's per-reference option.
    ///
    /// Object tracking otherwise runs at its own rate - a few hertz, enough for a thing on a table - and a
    /// held object that is moving needs more. The choice is ARKit's per reference object and this sets it for
    /// every reference this session loads; on visionOS 26 the option does not exist, so the objects are
    /// tracked at the default rate and [`AppleSession::objects_high_frame_rate`] says so.
    ///
    /// A session without this asks for the default, which is what every reference gets unless told otherwise.
    pub fn with_high_frame_rate_object_tracking(mut self) -> Self {
        self.high_frame_rate_objects = true;
        self
    }

    /// Ask for the camera stream.
    ///
    /// ARKit delivers frames only to an app with the camera entitlement; without it the provider is made and
    /// never answers, which `AppleSession::camera_frame` reads as no frame. The same entitlement and the same
    /// request bring up the camera region provider, which watches rectangles of the room on request and does
    /// nothing until one is added. A session without this does not ask, which is the default because a camera
    /// nobody wanted should not be opened.
    pub fn with_camera(mut self) -> Self {
        self.camera = true;
        self
    }

    /// Promise that the picture covers `field_of_view`, which the fidelity provider then checks.
    ///
    /// The promise is part of the configuration the provider is made from, so it has to be made here,
    /// before the session exists. ARKit reports, with the device-fit measurement, whether the promised
    /// region was seen in full and, when it is checking one, the boundary each eye actually had - see
    /// [`AppleSession::field_of_view_valid`] and [`AppleSession::field_of_view_anchor`].
    ///
    /// A session without this promises nothing and is asked nothing: it still reports the fit, but
    /// `field_of_view_valid` answers `None` because there is no promise to have kept.
    pub fn with_field_of_view(mut self, field_of_view: FieldOfView) -> Self {
        self.field_of_view = Some(field_of_view);
        self
    }

    /// The Metal device the layer draws with, which is the device wgpu must be given.
    ///
    /// This is the core's device story from the other side, and it is worth naming: the renderer is supposed
    /// to make the device and tell the session, but on visionOS the compositor owns the device, because the
    /// textures it hands out belong to one. So the app takes this and makes wgpu adopt it, and what the
    /// renderer hands to [`connect`](wxr::Backend::connect) is the queue it draws on - which the session
    /// needs, because presenting is committing a command buffer on that same queue.
    ///
    /// Handing it to wgpu is a step this crate cannot take for the app, and what is known about it is worth
    /// writing down rather than leaving to be rediscovered. wgpu's Metal backend enumerates devices with
    /// `MTLCopyAllDevices`, so on a device with one - which visionOS is - an ordinary `request_adapter` lands
    /// on this same device and nothing needs adopting. A caller that wants to be certain has
    /// `wgpu-hal`'s `metal::Adapter::new(&device)`, which is public, and then
    /// `Instance::create_adapter_from_hal` - which needs a whole `ExposedAdapter`, and the function that
    /// builds one properly (`AdapterShared::expose`) is private, so its `AdapterInfo` has to be assembled by
    /// hand. That field is for reporting; the device is the part that matters, and it is the one being handed
    /// over here.
    pub fn device(&self) -> Retained<ProtocolObject<dyn MTLDevice>> {
        // SAFETY: the layer renderer is live and this crate holds a reference to it.
        unsafe { objc2_compositor_services::cp_layer_renderer_get_device(&self.renderer) }
    }
}

impl wxr::Backend for AppleBackend {
    /// The renderer's queue. See [`AppleBackend::device`] for why it is not a device.
    type Device = wgpu::Queue;
    type Session = AppleSession;

    /// What the device's ARKit can provide and the layer the app already configured can do, before a
    /// session exists: `arkit::supported_features` for the room, and the layer's foveation flag, which the
    /// app chose in Swift.
    ///
    /// Two things are deliberately absent because the platform answers them only with a session: whether
    /// the wearer granted the room's permissions, and whether a connected controller has an actuator for
    /// [`wxr::Features::HAPTICS`]. Both are reported by [`wxr::Session::features`] once the session is made.
    fn probe(&self) -> wxr::Features {
        let mut features = crate::arkit::supported_features();
        if foveation(&self.renderer) {
            features = features.union(wxr::Features::FOVEATION);
        }
        features
    }

    /// The immersive space's style is the app's choice in its own language, and `set_blend` is how it reaches
    /// this session afterwards - so there is no mode to ask for here either.
    fn connect(
        &self,
        queue: wgpu::Queue,
        _mode: wxr::SessionMode,
    ) -> Result<AppleSession, wxr::Error> {
        Ok(AppleSession::new(
            self.renderer.clone(),
            queue,
            self.image_group.as_deref(),
            &self.objects,
            self.high_frame_rate_objects,
            self.camera,
            self.field_of_view.as_ref(),
        ))
    }
}
