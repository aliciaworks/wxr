//! The C functions that neither binding crate declares.
//!
//! `objc2-compositor-services` is generated from Apple's headers and binds most of CompositorServices - but
//! not the five calls this backend needs to place an eye. `cp_view_get_transform`,
//! `cp_drawable_compute_projection`, `cp_drawable_set_depth_range`, `cp_drawable_get_depth_range` and
//! `cp_drawable_set_device_anchor` are
//! real: Apple's own C guide,
//! [Drawing fully immersive content using Metal](https://developer.apple.com/documentation/compositorservices/drawing-fully-immersive-content-using-metal),
//! calls them, and WebKit soft-links `cp_view_get_transform` for exactly the reason this file exists. So
//! they are declared here from those signatures, with the note that says why they are not in the crate
//! above them.
//!
//! **Nothing here is from memory.** [`Tools/check_apple_sys.py`](https://github.com/aliciaworks/wxr/blob/main/Tools/check_apple_sys.py) reads Apple's headers out of an SDK mirror
//! - the same headers an extractor without extended-attribute support reads as empty, which is what made
//!   this file unverifiable for a while - and compares each name, its argument count and the shape of what it
//!   returns; where the mirror has no header for something, WebKit's soft-link headers and Apple's
//!   documentation do. It runs in CI, and that is the whole of what makes a file of `extern "C"` a thing to
//!   keep rather than a thing to fear: a wrong signature compiles here and fails on a device, and there is no
//!   device here.
//!
//! **The opening is a projection matrix and not tangents.** `cp_view_get_tangents` is
//! `API_DEPRECATED("Use cp_drawable_compute_projection instead", visionos(1.0, 2.0))`, unavailable on macOS,
//! and refused outright by a mixed-reality layer ("For mixed reality experiences please use
//! cp_drawable_compute_projection"), so this backend asks the drawable for the matrix and reads the four
//! angles back out of it with `wxr_render::angles`. That is why the call takes the drawable and a view index
//! rather than the view: the matrix depends on the depth range the drawable was given, which `set_depth_range`
//! below can change.
//!
//! ARKit is the other half, and now almost all of it comes from the generated `objc2-ar-kit` crate - ARKit
//! read from the SDK that has its visionOS C module. What is left here is the calls whose signature
//! *carries* a `simd` type - a matrix or a vector returned by value, and `objc2`'s translator cannot
//! express `simd` in a function yet - which is why every one of them crosses the shim below rather than
//! being declared here, and one call the binding refuses: `ar_accessory_get_name` answers with null for an
//! accessory ARKit has no name for, and the generated method was taught the pointer cannot be null. The
//! simd return is also why the types are `repr(C)` and aligned: Apple
//! writes one with SIMD stores into a slot assumed to be sixteen-byte aligned, and a Rust `[[f32; 4]; 4]`
//! has an alignment of four - a crash waiting for a device, and the sort of thing that is invisible until
//! it is not.
//!
//! The list has grown once already and will grow again the same way: a generated crate misses a call, the
//! call is one Apple's own code uses, and the header is what says so. [`ar_skeleton_joint_get_anchor_from_joint_transform`](https://developer.apple.com/documentation/arkit/ar_skeleton_joint_get_anchor_from_joint_transform)
//! is one of them, and it is the one that turned hand tracking from a palm into a skeleton - see
//! `arkit::skeleton`. The accessory anchor's velocity getters cross it with three floats written rather than
//! sixteen, and the stereo viewpoints' two matrices are the newest: ARKit returns one per eye, and where
//! each eye sits on the head is a `simd_float4x4` like the rest.

use std::ffi::c_void;

use objc2_compositor_services::{cp_axis_direction_convention, cp_drawable_t, cp_view_t};

/// `simd_float4x4`: four columns of four floats, sixteen-byte aligned, column-major as `simd` stores them.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Float4x4(pub [f32; 16]);

/// `simd_float3x3`: three columns of three floats in a sixteen-byte lane, sixteen-byte aligned.
///
/// The fourth lane of each column is padding, so this is twelve floats rather than nine - the same reason
/// `simd_float3` crosses the shim as three and not four. `Float3x3::columns` drops the padding for a
/// `Mat3`.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Float3x3(pub [f32; 12]);

impl Float3x3 {
    /// The nine values a `Mat3` takes, with each column's padding lane removed.
    pub fn columns(self) -> [f32; 9] {
        let c = self.0;
        [c[0], c[1], c[2], c[4], c[5], c[6], c[8], c[9], c[10]]
    }
}

/// `simd_float2`: two floats, eight-byte aligned.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Float2(pub [f32; 2]);

/// An ARKit anchor, as the hand-written calls below take it: the opaque pointer the generated crate hands
/// out, with the object it points at left to the type that owns it.
pub type ArDeviceAnchor = *mut c_void;

/// A world anchor the same way, for the two calls that create one and place it.
pub type ArWorldAnchor = *mut c_void;

/// A camera region anchor the same way, for the call that creates one from a transform and a size.
pub type ArCameraRegionAnchor = *mut c_void;

mod arkit;
pub use arkit::*;

// SAFETY: every `simd`-typed call below is made through `apps/visionos/wxr_compositor_shim.c`, which clang
// compiles against the real headers, and the wrappers here are its plain-float side: a `simd` vector is
// passed and returned in SIMD registers and a stable Rust `extern` cannot say that, so no `simd` type is
// declared in this file at all. What is declared as C here is the set of pointer-and-scalar calls the
// wrapper does not need a shim for - `cp_drawable_set_device_anchor` - and the shim functions themselves.
//
// The wrappers are `pub unsafe fn` with bodies, not `pub fn ... ;` declarations, so
// `Tools/check_apple_sys.py` - which looks `pub fn` up in Apple's headers - reads only
// `cp_drawable_set_device_anchor` from this file. The Apple calls behind the shim are checked where the shim
// is compiled, by clang, against the same headers.

#[link(name = "CompositorServices", kind = "framework")]
unsafe extern "C-unwind" {
    /// The head position and orientation to apply to the frame, which the compositor uses to reproject it
    /// if the prediction the app made turns out to be off.
    ///
    /// A pointer argument and a pointer return, so it needs no shim.
    pub fn cp_drawable_set_device_anchor(drawable: cp_drawable_t, device_anchor: ArDeviceAnchor);
}

// The shim, which is `crates/wxr-apple/wxr_compositor_shim.c` in this crate but compiled by whatever
// links the app: it is C, and a `staticlib` does not carry an object a build script produced, so the
// step belongs to the final link - `apps/visionos/build.sh` here, and the same one in a consumer.
unsafe extern "C" {
    /// Writes the transform from a view's space to the device's into `out`.
    fn wxr_cp_view_get_transform(view: cp_view_t, out: *mut f32);
    /// Writes the projection matrix for one of a drawable's views into `out`.
    fn wxr_cp_drawable_compute_projection(
        drawable: cp_drawable_t,
        normalized_device_coordinates_convension: cp_axis_direction_convention,
        view_index: usize,
        out: *mut f32,
    );
    /// Sets a drawable's reverse-Z depth range, the far plane first.
    fn wxr_cp_drawable_set_depth_range(drawable: cp_drawable_t, far: f32, near: f32);
    /// Writes a drawable's reverse-Z depth range into `out`, the far plane first.
    fn wxr_cp_drawable_get_depth_range(drawable: cp_drawable_t, out: *mut f32);
}

/// The transform from the view's space to the device's: the eye's own place in device space.
///
/// Apple's guide calls this `deviceFromView` and composes it as `originFromDevice * deviceFromView` for
/// the world-from-eye transform - so it is a pose, not a view matrix, and it is *not* inverted here.
///
/// # Safety
///
/// `view` must be a live `cp_view_t`.
pub unsafe fn cp_view_get_transform(view: cp_view_t) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe { wxr_cp_view_get_transform(view, out.as_mut_ptr()) };
    Float4x4(out)
}

/// The projection matrix for one of a drawable's views.
///
/// This is what a mixed-reality layer wants instead of `cp_view_get_tangents`, which the compositor refuses
/// there outright ("For mixed reality experiences please use cp_drawable_compute_projection"). The matrix is
/// read back into the four openings by `wxr_render::angles`. `right_up_back` is the convention this renderer
/// draws with - right-handed, looking down -Z.
///
/// # Safety
///
/// `drawable` must be a live `cp_drawable_t` for the current frame.
pub unsafe fn cp_drawable_compute_projection(
    drawable: cp_drawable_t,
    normalized_device_coordinates_convension: cp_axis_direction_convention,
    view_index: usize,
) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe {
        wxr_cp_drawable_compute_projection(
            drawable,
            normalized_device_coordinates_convension,
            view_index,
            out.as_mut_ptr(),
        )
    };
    Float4x4(out)
}

/// The near and far planes the app drew with, so that the compositor can use the drawable's own depth
/// buffer to reproject the frame.
///
/// The pair is passed far first and near second, which reads like a mistake and is not: the depth a
/// `CompositorServices` drawable wants is reverse-Z, where nearer is the larger value. Apple's own guide
/// reads the getter's pair the same way round (`depth_range[0]` far, `depth_range[1]` near), and a setter
/// that disagreed with its own getter would be a trap. The near plane also has a floor: the compositor
/// refuses anything closer than 0.1 m.
///
/// # Safety
///
/// `drawable` must be a live `cp_drawable_t` for the current frame.
pub unsafe fn cp_drawable_set_depth_range(drawable: cp_drawable_t, depth_range: Float2) {
    // SAFETY: the caller's contract is the shim's.
    unsafe { wxr_cp_drawable_set_depth_range(drawable, depth_range.0[0], depth_range.0[1]) };
}

/// The near and far planes a drawable is using now, far first - the pair the compositor will reproject this
/// frame with, which is the app's if it set one and the layer configuration's if it did not.
///
/// # Safety
///
/// `drawable` must be a live `cp_drawable_t` for the current frame.
pub unsafe fn cp_drawable_get_depth_range(drawable: cp_drawable_t) -> Float2 {
    let mut out = [0.0f32; 2];
    // SAFETY: the caller's contract is the shim's, and `out` is two contiguous `f32`s.
    unsafe { wxr_cp_drawable_get_depth_range(drawable, out.as_mut_ptr()) };
    Float2(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape and the alignment, both of which are load-bearing rather than tidy: `simd_float4x4` is
    /// sixty-four bytes in four SIMD registers and Apple's own code stores it into a slot it assumes is
    /// sixteen-byte aligned, and `Float2` is the `simd_make_float2` the depth range is passed as. None of
    /// it is checked by the compiler - a `repr(Rust)` wrapper over `[f32; 16]` would compile, link and
    /// carry an alignment of four.
    #[test]
    fn a_value_crossing_the_shim_is_the_size_and_alignment_simd_gives_it() {
        assert_eq!(std::mem::size_of::<Float4x4>(), 64);
        assert_eq!(std::mem::align_of::<Float4x4>(), 16);
        assert_eq!(std::mem::size_of::<Float2>(), 8);
        assert_eq!(std::mem::align_of::<Float2>(), 8);
    }

    /// What makes every transform in this file composable: `simd_float4x4` lays its four columns out one
    /// after another in memory, and that is what `Mat4::from_cols_array` reads. The two agree or a head
    /// comes out transposed - a pose that looks like a rotation about the wrong axis rather than an error,
    /// which is the kind of thing a device shows and a compiler never does.
    #[test]
    fn a_matrix_from_the_shim_is_column_major_the_way_glams_is() {
        let shim = Float4x4(std::array::from_fn(|index| index as f32));
        let matrix = wxr::glam::Mat4::from_cols_array(&shim.0);
        assert_eq!(matrix.x_axis, wxr::glam::Vec4::new(0.0, 1.0, 2.0, 3.0));
        assert_eq!(matrix.y_axis, wxr::glam::Vec4::new(4.0, 5.0, 6.0, 7.0));
        assert_eq!(matrix.w_axis, wxr::glam::Vec4::new(12.0, 13.0, 14.0, 15.0));
    }
}
