//! The camera: the picture ARKit can hand over, and the parameters that make it a measurement.
//!
//! An XR app that wants to do its own computer vision has one place to get the picture, and this is it.
//! `ar_camera_frame_provider_t` is a push provider like barcodes: it reports frames through an update handler
//! on a queue, and each frame carries one or more samples - the left and right cameras are separate samples
//! of the same instant - with a `CVPixelBuffer` and the exposure metadata.
//!
//! **The video format is chosen, not configured by the app.** ARKit asks which formats the device supports
//! for the main camera and a set of positions; this takes the first one it is offered. That is enough for a
//! backend whose job is to say where the frames come from, and it keeps the platform's own list as the only
//! list - a format written down here would be a claim about hardware this crate cannot see.
//!
//! **What the device gave is read back, because it was not chosen here.** An app that gets a `BGRA` buffer at
//! half the resolution it expected has to be able to see that, so the size, the frame duration range, the
//! pixel format, the camera and the rectification are copied out once and answered as a [`CameraFormat`].
//! The rectification getter is a visionOS 26 symbol; on an older system the answer is `Unknown`, which is
//! true rather than a guess.
//!
//! **An enterprise entitlement is required, and its absence is not an error.** The header says so on every
//! call: without the entitlement the provider is created and never reports a frame. That is exactly the
//! `None` a session without the provider would answer, so an app reads `camera_frame` and gets nothing rather
//! than a failure it cannot act on.
//!
//! **The buffer crosses threads as an address.** The update handler runs on this backend's own queue, and a
//! `CFRetained<CVPixelBuffer>` is not something to claim is `Send`. So the callback takes the `+1` it was given,
//! stores its address, and the frame's copy turns it back into a `CFRetained` on the caller's thread. A newer
//! frame replaces an older one that was never read, and the replacement releases the older buffer - a frame
//! the app did not look at is one this backend does not keep.
//!
//! **One sample is the frame's own.** ARKit marks a primary sample, the one the frame's pose belongs to, and
//! [`CameraFrame::primary`] finds it by asking ARKit whether each enumerated sample is that one rather than
//! guessing a side. An app that wants the picture the pose is for, and not merely the left one, reads it
//! there.
//!
//! **The parameters are per sample, because exposure is per camera.** Capture time, mid-exposure time,
//! exposure duration, colour temperature and which camera it was all come from
//! `ar_camera_frame_sample_get_camera_frame_parameters`; the sample is the unit, not the frame.
//!
//! **The intrinsics and extrinsics cross the shim, not the generated binding.** Both are `simd` values
//! returned by value, which `objc2`'s translator cannot express - the same reason every transform in the
//! backend goes through `crate::sys`. The intrinsics are a `simd_float3x3` whose columns are padded to four
//! floats, so the shim writes twelve and `Float3x3::columns` drops the padding; the extrinsics are the
//! usual 4x4. Without them a `CVPixelBuffer` is a picture, and with them it is a measurement.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Mutex;

use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2_ar_kit::{
    ar_camera_frame_parameters_t, ar_camera_frame_provider_t, ar_camera_frame_sample_t,
    ar_camera_frame_samples_t, ar_camera_frame_t, ar_camera_position_t, ar_camera_type_t,
    ar_camera_video_format_t, ar_camera_video_formats_t, ar_data_providers_t,
};
use objc2_core_foundation::CFRetained;
use objc2_core_video::CVPixelBuffer;
use wxr::glam::{Mat3, Mat4};

use super::as_data_provider;
use crate::sys;

mod format;

use format::position_of;
pub use format::{CameraFormat, CameraPosition, CameraType, Rectification};

/// One camera's picture at one instant, and what the camera was doing when it took it.
pub struct CameraSample {
    /// The pixel buffer, owned by this value. Its format is `pixel_format`, and its dimensions are
    /// `width` and `height`.
    pub buffer: CFRetained<CVPixelBuffer>,
    /// The buffer's width in pixels.
    pub width: usize,
    /// The buffer's height in pixels.
    pub height: usize,
    /// The CoreVideo pixel format type, such as `'BGRA'` or `'420f'`.
    pub pixel_format: u32,
    /// Which camera this sample came from.
    pub position: CameraPosition,
    /// The frame's capture time, in seconds on ARKit's clock.
    pub capture_timestamp: f64,
    /// The midpoint of the exposure, in seconds on the same clock - the time a pose should be matched to.
    pub mid_exposure_timestamp: f64,
    /// How long the frame was exposed, in seconds.
    pub exposure_duration: f64,
    /// The white balance's correlated colour temperature, in kelvin.
    pub color_temperature: u32,
    /// The camera's intrinsics: focal lengths and principal point, in pixels.
    pub intrinsics: Mat3,
    /// The camera's extrinsics: the 4x4 transform Apple reports beside the intrinsics, in ARKit's world.
    pub extrinsics: Mat4,
    /// Whether this is the sample the frame's pose belongs to - ARKit's primary sample, exactly one per
    /// frame.
    pub primary: bool,
}

/// One frame: every camera sample ARKit delivered together.
pub struct CameraFrame {
    /// The samples in the order ARKit enumerated them, usually one per camera.
    pub samples: Vec<CameraSample>,
}

impl CameraFrame {
    /// The sample the frame's pose belongs to, which ARKit calls the primary one.
    ///
    /// `None` only if ARKit answered with a primary sample that is not among the ones it enumerated - the
    /// two lists are the same frame, so that should not happen, and an answer of `None` is still better than
    /// picking a camera by position and calling it primary.
    pub fn primary(&self) -> Option<&CameraSample> {
        self.samples.iter().find(|sample| sample.primary)
    }
}

/// The camera: the provider, the format it was set up with, and the newest frame that was not read.
pub(super) struct Camera {
    /// Held for the lifetime of the session: dropping it is not how a provider is removed from a running
    /// session.
    _provider: Retained<ar_camera_frame_provider_t>,
    /// Held because the update handler is registered for this format, and the format must outlive the
    /// registration. The description below is read out of it once, because none of it changes.
    _format: Retained<ar_camera_video_format_t>,
    /// What the format is, read from ARKit at start.
    format: CameraFormat,
    /// Held because the handler's queue must outlive the handler.
    _queue: DispatchRetained<DispatchQueue>,
    /// Leaked, like every handler context here: ARKit may call the handler after the session is dropped.
    latest: &'static Mutex<Option<Snapshot>>,
}

/// The frame the callback kept, before it is turned back into owned samples on the caller's thread.
struct Snapshot {
    samples: Vec<RawSample>,
}

/// One sample with its `+1` pixel buffer as an address rather than a pointer that claims `Send`.
struct RawSample {
    /// The address of a `+1` `CVPixelBuffer`, released by `Drop` unless it is taken out by a frame.
    buffer: usize,
    width: usize,
    height: usize,
    pixel_format: u32,
    position: CameraPosition,
    capture_timestamp: f64,
    mid_exposure_timestamp: f64,
    exposure_duration: f64,
    color_temperature: u32,
    intrinsics: Mat3,
    extrinsics: Mat4,
    primary: bool,
}

impl Camera {
    /// Start the camera provider, or `None` on a device without one.
    ///
    /// # Safety
    ///
    /// `providers` must be a live collection.
    pub(super) unsafe fn start(providers: &ar_data_providers_t) -> Option<Self> {
        // SAFETY: the calls build ARKit objects and hand the provider to the collection the session
        // retains; support is asked first, because a provider on a device that has none answers nothing.
        unsafe {
            if !ar_camera_frame_provider_t::is_supported() {
                return None;
            }
            // The main camera, either side: the first format the device offers is the one this backend
            // uses, because the list is ARKit's and this crate has no reason to prefer one over another.
            let formats = ar_camera_video_format_t::supported_video_formats(
                ar_camera_type_t::main,
                ar_camera_position_t::left | ar_camera_position_t::right,
            );
            let mut first: Option<Retained<ar_camera_video_format_t>> = None;
            ar_camera_video_formats_t::enumerate_video_formats_f(
                &formats,
                std::ptr::from_mut(&mut first).cast::<c_void>(),
                first_format,
            );
            let format = first?;
            let description = CameraFormat::of(&format);
            let provider = ar_camera_frame_provider_t::new();
            ar_data_providers_t::add_data_provider(providers, as_data_provider(&provider));
            // A queue of this backend's own, and not `NULL`: the main queue is where an app waits for
            // the compositor, and a frame read behind one is a frame that arrived after it was drawn.
            let queue = DispatchQueue::new(Some(c"wxr.camera"), None);
            let latest: &'static Mutex<Option<Snapshot>> = Box::leak(Box::new(Mutex::new(None)));
            ar_camera_frame_provider_t::set_update_handler_f(
                &provider,
                &format,
                Some(&queue),
                latest as *const _ as *mut c_void,
                Some(updated),
            );
            Some(Self {
                _provider: provider,
                _format: format,
                format: description,
                _queue: queue,
                latest,
            })
        }
    }

    /// The format the provider was set up with.
    pub(super) fn format(&self) -> CameraFormat {
        self.format
    }

    /// The newest frame, taken out of the mailbox, or `None` if none has arrived since the last call.
    pub(super) fn frame(&self) -> Option<CameraFrame> {
        let mut latest = self.latest.lock().ok()?;
        let snapshot = latest.take()?;
        Some(snapshot.into_frame())
    }
}

impl Snapshot {
    /// Take the `+1` buffers back into owned samples, one per camera.
    fn into_frame(self) -> CameraFrame {
        CameraFrame {
            samples: self
                .samples
                .into_iter()
                .map(RawSample::into_owned)
                .collect(),
        }
    }
}

impl RawSample {
    /// Read one sample, taking ownership of its pixel buffer's `+1`.
    ///
    /// # Safety
    ///
    /// `sample` must be live.
    unsafe fn of(sample: &ar_camera_frame_sample_t, primary: bool) -> Self {
        // SAFETY: the sample is live, and the parameters and pixel buffer are owned by it for the call.
        unsafe {
            let parameters = ar_camera_frame_sample_t::camera_frame_parameters(sample);
            let parameters_ptr = Retained::as_ptr(&parameters).cast::<c_void>();
            let buffer = ar_camera_frame_sample_t::pixel_buffer(sample);
            let width = buffer.width();
            let height = buffer.height();
            let pixel_format = buffer.pixel_format_type();
            let position = position_of(ar_camera_frame_parameters_t::camera_position(&parameters));
            Self {
                buffer: CFRetained::into_raw(buffer).as_ptr() as usize,
                width,
                height,
                pixel_format,
                position,
                capture_timestamp: ar_camera_frame_parameters_t::capture_timestamp(&parameters),
                mid_exposure_timestamp: ar_camera_frame_parameters_t::mid_exposure_timestamp(
                    &parameters,
                ),
                exposure_duration: ar_camera_frame_parameters_t::exposure_duration(&parameters),
                color_temperature: ar_camera_frame_parameters_t::color_temperature(&parameters),
                intrinsics: Mat3::from_cols_array(
                    &sys::ar_camera_frame_parameters_get_intrinsics(parameters_ptr).columns(),
                ),
                extrinsics: Mat4::from_cols_array(
                    &sys::ar_camera_frame_parameters_get_extrinsics(parameters_ptr).0,
                ),
                primary,
            }
        }
    }

    /// Turn the stored address back into an owned sample.
    ///
    /// The `ManuallyDrop` is what stops `Drop` from releasing a buffer this function is taking ownership of.
    fn into_owned(self) -> CameraSample {
        let this = std::mem::ManuallyDrop::new(self);
        // SAFETY: the address is a `+1` buffer this value owns, and the `ManuallyDrop` gives that ownership to
        // the returned `CFRetained` instead of releasing it.
        let buffer = unsafe {
            CFRetained::from_raw(
                NonNull::new(this.buffer as *mut CVPixelBuffer)
                    .expect("a sample always carries a pixel buffer"),
            )
        };
        CameraSample {
            buffer,
            width: this.width,
            height: this.height,
            pixel_format: this.pixel_format,
            position: this.position,
            capture_timestamp: this.capture_timestamp,
            mid_exposure_timestamp: this.mid_exposure_timestamp,
            exposure_duration: this.exposure_duration,
            color_temperature: this.color_temperature,
            intrinsics: this.intrinsics,
            extrinsics: this.extrinsics,
            primary: this.primary,
        }
    }
}

impl Drop for RawSample {
    /// Release a buffer that was replaced before the app read it.
    fn drop(&mut self) {
        let Some(pointer) = NonNull::new(self.buffer as *mut CVPixelBuffer) else {
            return;
        };
        // SAFETY: the address is a `+1` buffer this value owns, and this is the one release it owes.
        drop(unsafe { CFRetained::from_raw(pointer) });
    }
}

/// The format enumerator: keep the first one, which is the choice this backend makes.
///
/// # Safety
///
/// Called by ARKit with the context of the `Option` the enumeration is filling, and a live format.
unsafe extern "C-unwind" fn first_format(
    context: *mut c_void,
    format: &ar_camera_video_format_t,
) -> bool {
    // SAFETY: the context is the slot the enumeration was given for this call.
    let slot = unsafe { &mut *context.cast::<Option<Retained<ar_camera_video_format_t>>>() };
    // SAFETY: the format is live for the call, and the retain is what lets it outlive the collection.
    *slot = unsafe { Retained::retain(format as *const ar_camera_video_format_t as *mut _) };
    // One format is enough: the remaining ones are other sizes and frame rates this backend does not rank.
    false
}

/// ARKit's update handler: copy the frame's samples into the mailbox, replacing an older unread one.
///
/// # Safety
///
/// Called by ARKit with the context the handler was started with, and a live frame.
unsafe extern "C-unwind" fn updated(context: *mut c_void, frame: &ar_camera_frame_t) {
    // SAFETY: the context is the address `start` leaked, which lives as long as the process does.
    let slot = unsafe { &*context.cast::<Mutex<Option<Snapshot>>>() };
    // SAFETY: the frame is live for the call, and `read` copies everything out of it.
    let snapshot = unsafe { read(frame) };
    if let Ok(mut latest) = slot.lock() {
        // The assignment drops the frame that was here, releasing buffers no one read.
        *latest = Some(snapshot);
    }
}

/// Every sample in one frame, copied out of it.
///
/// # Safety
///
/// `frame` must be live.
unsafe fn read(frame: &ar_camera_frame_t) -> Snapshot {
    // SAFETY: the frame is live, and the two collections it answers with are `+1` and owned by `samples`
    // and `primary` until this function returns.
    unsafe {
        let samples = ar_camera_frame_t::frame_samples(frame);
        let primary = ar_camera_frame_t::primary_frame_sample(frame);
        let mut state = Collecting {
            samples: Vec::with_capacity(ar_camera_frame_samples_t::count(&samples)),
            // The primary outlives the enumeration through this binding, so a raw pointer is enough.
            primary: Retained::as_ptr(&primary),
        };
        ar_camera_frame_samples_t::enumerate_frame_samples_f(
            &samples,
            std::ptr::from_mut(&mut state).cast::<c_void>(),
            collect,
        );
        Snapshot {
            samples: state.samples,
        }
    }
}

/// The vector an enumeration fills, and the primary sample every one of them is compared against.
struct Collecting {
    samples: Vec<RawSample>,
    /// Borrowed from the `+1` the caller of `read` holds for the length of the enumeration.
    primary: *const ar_camera_frame_sample_t,
}

/// ARKit's sample enumerator: copy one sample's answer into the vector the call made.
///
/// # Safety
///
/// Called by ARKit with the context of the `Collecting` the enumeration is filling, and a live sample.
unsafe extern "C-unwind" fn collect(
    context: *mut c_void,
    sample: &ar_camera_frame_sample_t,
) -> bool {
    // SAFETY: the context is the `Collecting` the enumeration was given for this call.
    let state = unsafe { &mut *context.cast::<Collecting>() };
    // SAFETY: the primary is the live `+1` the caller of `read` holds, and the sample is live for the call.
    let primary = unsafe {
        ar_camera_frame_sample_t::is_equal_to_camera_frame_sample(
            Some(&*state.primary),
            Some(sample),
        )
    };
    // SAFETY: as above, and `RawSample::of` copies everything out of the sample.
    state
        .samples
        .push(unsafe { RawSample::of(sample, primary) });
    true
}
