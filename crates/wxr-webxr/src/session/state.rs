use wxr::SpaceKind;

use super::*;

#[derive(Default)]
pub(super) struct Inner {
    pub(super) session: Option<XrSession>,
    /// The frame the animation callback put here until `begin` takes it.
    pub(super) frame: Option<XrFrame>,
    /// Whether a frame has been asked for and has not arrived.
    ///
    /// It is what keeps `request_frame` from asking twice: the browser holds one callback at a time, and the
    /// second ask would replace the first - so the callback it then calls is a closure this side has dropped,
    /// which is an exception in the animation callback rather than a frame.
    pub(super) awaiting: bool,
    /// The app's frame loop, run by the animation callback while the `XRFrame` is still active.
    ///
    /// Frame calls throw `InvalidStateError` once the callback that delivered the frame returns, and an
    /// opaque texture is invalid after it too, so the frame can only be used from here.
    pub(super) handler: Option<Box<dyn FnMut()>>,
}

/// A reference space, which the browser hands over as a promise rather than as an object.
///
/// The promise is kept while it is pending because an offset space is made *from* another one and has to wait
/// for the same answer. It is `None` once the browser has settled the request, whether it answered with a space
/// or refused, because the promise will not resolve again.
pub(super) struct Space {
    /// The kind this slot was made as. A handle names it only when its own kind matches.
    pub(super) kind: SpaceKind,
    pub(super) space: Option<XrReferenceSpace>,
    pub(super) promise: Option<js_sys::Promise>,
    /// Whether the browser settled the request by refusing it.
    ///
    /// A refused space and one still being promised both have no `space` and no `promise`, and they are not
    /// the same answer: one is a session that has not started yet, the other is a space this browser does not
    /// have. Keeping the difference is what lets [`WebXrSession::resolved_space`] answer `NoSpace` for the
    /// second rather than leaving a caller with no eyes and no reason for them.
    pub(super) refused: bool,
    /// The `reset` handler, kept alive for as long as the space is: a closure the browser holds and this drops
    /// is a closure that stops being called. Nothing reads it - holding it is the work.
    #[allow(dead_code, reason = "held for its lifetime, not for a call")]
    pub(super) on_reset: Option<Closure<dyn FnMut(Event)>>,
}

/// One of the frame's images: the colour texture, and the depth buffer the layer gave with it.
///
/// They are one thing here because the compositor hands them over as one - both come from the same sub-image -
/// and because that is what lets an importer answer for both. A layer made without a depth format has no depth
/// texture, which is why this one is an `Option`: the specification says it is nullable.
pub struct FrameImage {
    /// The sub-image's colour texture, as the WebGPU binding hands it over.
    pub color: JsValue,
    /// The matching depth texture, or `None` when the projection layer has no depth attachment.
    pub depth: Option<JsValue>,
}

/// The binding and the layer, which only exist together: a binding with no layer presents nothing.
pub(super) struct Gpu {
    pub(super) binding: XrgpuBinding,
    pub(super) layer: XrProjectionLayer,
}

/// A live WebXR session.
pub struct WebXrSession {
    pub(super) inner: Rc<RefCell<Inner>>,
    pub(super) connect: Rc<RefCell<Connect>>,
    /// The animation callback, kept alive for as long as the session is: a closure that is dropped is a
    /// closure the browser stops calling.
    pub(super) callback: Option<Closure<dyn FnMut(f64, XrFrame)>>,
    /// The frame `begin` took out of the slot, kept for the one call that needs it: `views` asks it for the
    /// viewer pose. `begin` used to take it and drop it, and `views` looked in the slot it was taken from -
    /// which is a session that locates no views, ever, and so draws nothing.
    pub(super) current: Option<XrFrame>,
    /// The `end` handler's flag, and the handler itself - same reason as the callback: a closure that is
    /// dropped is a closure the browser stops calling.
    pub(super) ended: Rc<Cell<bool>>,
    pub(super) on_end: Option<Closure<dyn FnMut()>>,
    /// Whether the display said its rate moved since the last poll, and the handler that says so.
    ///
    /// The handler carries no rate worth reading: WebXR's event has no field for one, and the answer is
    /// `frameRate`, so the handler only reports that there is news and the poll reads the rate itself. That
    /// also keeps the `XRSession` out of the closure, which would otherwise be a cycle.
    pub(super) rate_changed: Rc<Cell<bool>>,
    pub(super) on_rate_change: Option<Closure<dyn FnMut(Event)>>,
    /// The `visibilitymaskchange` handler, kept alive for the same reason as the two above. `None` is a
    /// browser that does not expose the attribute, and then every view is wholly visible.
    pub(super) on_visibility_mask:
        Option<Closure<dyn FnMut(crate::sys::XrVisibilityMaskChangeEvent)>>,
    /// Whether `Lost` has been said, so that the end of a session is news once.
    pub(super) lost: bool,
    /// Spaces, each a slot: the request is a promise, so a space exists a frame or two after it is asked for.
    pub(super) spaces: Vec<Rc<RefCell<Space>>>,
    pub(super) state: wxr::State,
    /// Whether the session is being shown, which is the browser's own `visibilityState`.
    pub(super) visibility: wxr::Visibility,
    /// The sources this session has seen, so an id from a frame and an id from an event are the same answer.
    pub(super) sources: input::Sources,
    /// The subscription to the session's six input events, once there is a session to subscribe to.
    pub(super) input: Option<input::Events>,
    /// The surfaces this session has seen, for the same reason as the sources: WebXR names one by the object it
    /// is, and a core plane carries a number.
    pub(super) planes: planes::Ids,
    /// The hit-test sources this session has asked for, each empty until the browser answers.
    pub(super) hit_sources: Vec<Rc<RefCell<hit::Slot>>>,
    /// The light probes this session has asked for, each empty until the browser answers.
    pub(super) light_probes: Vec<Rc<RefCell<crate::light::Slot>>>,
    /// This frame's depth buffer, kept for as long as the reference into it is handed out.
    pub(super) depth_image: Option<JsValue>,
    /// How much foveation the app asked for, if it asked: `None` leaves the layer's own default alone.
    pub(super) foveation: Option<f32>,
    /// The anchors this session has asked for, each empty until the browser answers.
    pub(super) anchors: Vec<Rc<RefCell<crate::anchors::Slot>>>,
    /// This frame's views, kept because depth is asked for one of them by object and not by index.
    pub(super) frame_views: Vec<XrView>,
    /// Reference-space `reset` events, which arrive on a space rather than on the session and are passed on
    /// from here.
    pub(super) reset: Rc<RefCell<VecDeque<wxr::Event>>>,
    /// Layer `redraw` events, which arrive on a layer and are passed on the same way - and for the same reason.
    pub(super) redraw: Rc<RefCell<VecDeque<wxr::Event>>>,
    /// The masks the browser has reported, by view index. `None` is a view whose mask has not been reported,
    /// which the specification makes the whole view being visible.
    pub(super) visibility_masks: Rc<RefCell<Vec<Option<wxr::VisibilityMask>>>>,
    /// Views whose mask changed since the last poll, so a change is news once.
    pub(super) visibility_mask_changed: Rc<RefCell<VecDeque<usize>>>,
    /// The device the app made, kept because a WebXR/WebGPU session needs it: the binding that hands out the
    /// textures is built from it, once, when the session arrives.
    pub(super) device: Option<wgpu::Device>,
    /// The binding and the layer, when the browser gave both. `None` is a session with a head, two eyes and a
    /// clock and no picture - which is what this backend has always been able to be, and says so.
    pub(super) gpu: Option<Gpu>,
    /// This frame's image, which both eyes share: one colour texture, and the depth that came with it.
    pub(super) image: Option<FrameImage>,
    /// What that texture said about itself, so `images` does not have to ask it twice.
    pub(super) meta: wxr::ImageMeta,
    /// The near and far planes the app asked for, kept because a session that has not arrived has no render
    /// state to put them on yet.
    pub(super) depth_range: Option<wxr::DepthRange>,
    /// Whether the app promised the picture covers the camera feed - WebXR's `passthroughFullyObscured` -
    /// kept for the same reason as `depth_range`: a render state arrives with the session.
    pub(super) passthrough_obscured: Option<bool>,
    /// The layers the app has made, each `None` once released. The index *is* the handle's id, which is why a
    /// release leaves a hole rather than shifting the ones after it.
    pub(super) layers: Vec<Option<crate::layers::Slot>>,
    /// This frame's picture of each layer, kept for as long as the reference into it is handed out - the same
    /// reason `depth_image` is kept, and the same reason it is dropped at the start of a frame.
    pub(super) layer_images: Vec<Option<FrameImage>>,
}
