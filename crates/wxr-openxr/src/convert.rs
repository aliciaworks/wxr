//! Platform values in the core's terms.
//!
//! Everything here is one direction or the other between what OpenXR reports and what the core says, kept
//! together so the mappings can be read next to each other.

use openxr as xr;

use wxr::glam::{Quat, Vec3};

/// What a Vulkan swapchain format is in the core's terms.
///
/// This is the one place the three backends differ on colour: WebXR and a compositor platform hand a format
/// over, and OpenXR is the one that makes the app *choose* from what the runtime offers. So the choice is made
/// by name, through `ash`'s constants rather than a magic number, and reported as what it is.
///
/// Eight bits first, because that is what every compositor must accept. A headset wants more than eight bits,
/// and that is a thing to add together with the tone map that makes it usable rather than a format to ask for
/// and hope for - so `Rgba16Float` is nameable here, and picking it is a decision for an app rather than a
/// default.
pub(crate) fn color_format(format: u32) -> wxr::ColorFormat {
    match format {
        f if f == ash::vk::Format::R8G8B8A8_SRGB.as_raw() as u32 => wxr::ColorFormat::Rgba8Srgb,
        f if f == ash::vk::Format::R8G8B8A8_UNORM.as_raw() as u32 => wxr::ColorFormat::Rgba8Unorm,
        f if f == ash::vk::Format::B8G8R8A8_SRGB.as_raw() as u32 => wxr::ColorFormat::Bgra8Srgb,
        f if f == ash::vk::Format::B8G8R8A8_UNORM.as_raw() as u32 => wxr::ColorFormat::Bgra8Unorm,
        f if f == ash::vk::Format::R16G16B16A16_SFLOAT.as_raw() as u32 => {
            wxr::ColorFormat::Rgba16Float
        }
        f if f == ash::vk::Format::A2B10G10R10_UNORM_PACK32.as_raw() as u32 => {
            wxr::ColorFormat::Rgb10a2Unorm
        }
        _ => wxr::ColorFormat::Unknown,
    }
}

/// Which OpenXR reference space a core one is.
pub(crate) fn reference_space(kind: wxr::SpaceKind) -> xr::ReferenceSpaceType {
    match kind {
        wxr::SpaceKind::Viewer => xr::ReferenceSpaceType::VIEW,
        wxr::SpaceKind::Local => xr::ReferenceSpaceType::LOCAL,
        wxr::SpaceKind::LocalFloor => xr::ReferenceSpaceType::LOCAL_FLOOR,
        // `STAGE` is the floor *and* the room the user walked in to define it, which is what bounded means.
        wxr::SpaceKind::BoundedFloor => xr::ReferenceSpaceType::STAGE,
        // An unbounded space is an extension; a runtime without it has `LOCAL`, and a caller that asked for
        // unbounded has got the space it asked for as closely as it exists.
        wxr::SpaceKind::Unbounded => xr::ReferenceSpaceType::LOCAL,
    }
}

/// Which core space an OpenXR reference space type is, when the core has one.
///
/// The other direction from [`reference_space`], and not a total one: a runtime may name a type this core has
/// no word for, and the caller leaves those out rather than calling one of its own spaces by their name. The
/// unbounded extensions are such types: this backend makes an unbounded space out of `LOCAL`, so a runtime's
/// `UNBOUNDED_MSFT` is not the space `SpaceKind::Unbounded` asks for.
pub(crate) fn space_kind(kind: xr::ReferenceSpaceType) -> Option<wxr::SpaceKind> {
    match kind {
        xr::ReferenceSpaceType::VIEW => Some(wxr::SpaceKind::Viewer),
        xr::ReferenceSpaceType::LOCAL => Some(wxr::SpaceKind::Local),
        xr::ReferenceSpaceType::LOCAL_FLOOR => Some(wxr::SpaceKind::LocalFloor),
        xr::ReferenceSpaceType::STAGE => Some(wxr::SpaceKind::BoundedFloor),
        _ => None,
    }
}

/// The core's pose as OpenXR's, which is the direction an offset space is made in.
pub(crate) fn posef(pose: wxr::Pose) -> xr::Posef {
    xr::Posef {
        orientation: xr::Quaternionf {
            x: pose.orientation.x,
            y: pose.orientation.y,
            z: pose.orientation.z,
            w: pose.orientation.w,
        },
        position: xr::Vector3f {
            x: pose.position.x,
            y: pose.position.y,
            z: pose.position.z,
        },
    }
}

/// An OpenXR pose in the core's terms.
pub(crate) fn pose(pose: xr::Posef) -> wxr::Pose {
    wxr::Pose {
        position: Vec3::new(pose.position.x, pose.position.y, pose.position.z),
        orientation: Quat::from_xyzw(
            pose.orientation.x,
            pose.orientation.y,
            pose.orientation.z,
            pose.orientation.w,
        ),
    }
}

/// How fast a space is moving, in the core's terms - `XrSpaceVelocity`, which OpenXR reports beside a location.
///
/// The struct is chained into `xrLocateSpace` and its two halves have a validity flag each, unlike WebXR's
/// nullable attributes: a runtime that tracks the direction of travel and not the rotation sets one flag and
/// leaves the other's vector zeroed, so the flags are what is read and not the numbers.
pub(crate) fn motion(velocity: &xr::SpaceVelocity) -> Option<wxr::Motion> {
    let vector = |value: xr::Vector3f| Vec3::new(value.x, value.y, value.z);
    let flags = velocity.velocity_flags;
    let motion = wxr::Motion {
        linear_velocity: flags
            .contains(xr::SpaceVelocityFlags::LINEAR_VALID)
            .then(|| vector(velocity.linear_velocity)),
        angular_velocity: flags
            .contains(xr::SpaceVelocityFlags::ANGULAR_VALID)
            .then(|| vector(velocity.angular_velocity)),
    };
    motion.is_known().then_some(motion)
}

/// An OpenXR field of view in the core's terms.
///
/// OpenXR gives the four directions as signed angles from the centre: for a symmetric field `angleRight`
/// and `angleUp` are positive, and `angleLeft` and `angleDown` are their negatives. The core keeps the four
/// openings as positive magnitudes, which is what a projection is built from.
pub(crate) fn field_of_view(fov: xr::Fovf) -> wxr::FieldOfView {
    wxr::FieldOfView {
        up: fov.angle_up,
        down: -fov.angle_down,
        left: -fov.angle_left,
        right: fov.angle_right,
    }
}

/// An OpenXR *surface* pose in the core's terms, and the one place the two conventions differ.
///
/// OpenXR puts a surface's normal on the pose's **+Z**: a plane's extent is measured along the pose's X and
/// Y, and a raycast hit's normal is "rotating {0, 0, 1} by this orientation". The core puts it on **+Y**,
/// which is what WebXR and ARKit say and what a caller has been reading on every other backend. So the
/// orientation turns and the position does not: a surface's centre is where it is whichever way the axes
/// are named.
///
/// That turn is one rotation about the pose's own X, and the spec spells out exactly this conversion in
/// `XR_MSFT_scene_understanding`:
///
/// > OpenXR uses an X-Y plane with +Z as the plane normal but other APIs may use an X-Z plane with +Y as
/// > the plane normal. The X-Y plane can be converted to an X-Z plane by rotating -pi/2 radians around the
/// > +X axis.
///
/// Which is what this is, written the other way round: the core's frame is OpenXR's turned by +pi/2, so that
/// the core's +Y lands where OpenXR's +Z was. Only +pi/2 and not -pi/2, and the direction is pinned by the
/// test below rather than by the prose - the note describes turning the plane, this turns the frame the
/// plane is described in.
pub(crate) fn surface(pose: wxr::Pose) -> wxr::Pose {
    wxr::Pose {
        position: pose.position,
        orientation: pose.orientation * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
    }
}

/// A point in a surface's own plane, in the core's terms.
///
/// The frame rotation [`surface`] applies to the pose applies to the points inside it too: OpenXR's in-plane Y
/// is the core's -Z, and X is X in both. Reading a contour without it puts every point on the wrong side of
/// the surface's X axis - a shape of the right size the wrong way round, which on a floor is an outline that
/// is still on the floor and no longer where the runtime said.
pub(crate) fn surface_point(point: wxr::glam::Vec2) -> wxr::glam::Vec2 {
    wxr::glam::Vec2::new(point.x, -point.y)
}

#[cfg(test)]
mod tests {
    use wxr::glam::Vec3;

    use super::*;

    /// How far off a direction is allowed to be, which is one part in a million and no more.
    const SLACK: f32 = 1e-6;

    /// OpenXR's left and down are negative; the core's are the magnitudes of the openings. Getting one of
    /// the pair backwards gives a projection whose width is a difference rather than a sum - and a symmetric
    /// field, where the two tangents cancel, no projection at all.
    #[test]
    fn an_openxr_field_of_view_is_four_positive_openings() {
        let core = field_of_view(xr::Fovf {
            angle_left: -0.6,
            angle_right: 0.4,
            angle_up: 0.3,
            angle_down: -0.2,
        });
        assert!((core.left - 0.6).abs() < SLACK);
        assert!((core.right - 0.4).abs() < SLACK);
        assert!((core.up - 0.3).abs() < SLACK);
        assert!((core.down - 0.2).abs() < SLACK);
    }

    /// A floor OpenXR found has its normal on +Z, and the core asks for it on +Y.
    ///
    /// This is the whole of what `surface` is for, and it is the test that would catch the rotation being
    /// the wrong way round - which turns every surface the wrong way up and looks like correct code.
    #[test]
    fn an_openxr_surface_normal_comes_out_on_the_cores_y() {
        let core = surface(wxr::Pose::IDENTITY);
        assert!((core.orientation * Vec3::Y - Vec3::Z).length() < SLACK);
    }

    /// And it points *away* from the surface the same way it did: a floor's normal is still up, and a
    /// conversion that flipped it would put every floor on the ceiling.
    #[test]
    fn a_surface_keeps_which_way_it_faces() {
        // OpenXR's normal for this plane is +Z, so its core normal has to be +Z too.
        let flipped = wxr::Pose {
            position: wxr::glam::Vec3::ZERO,
            orientation: Quat::from_rotation_y(std::f32::consts::PI),
        };
        let core = surface(flipped);
        assert!((core.orientation * Vec3::Y - Vec3::NEG_Z).length() < SLACK);
    }

    /// A surface's centre is where it is whichever way the axes are named.
    #[test]
    fn a_surface_keeps_where_its_centre_is() {
        let pose = wxr::Pose {
            position: Vec3::new(1.0, 2.0, 3.0),
            orientation: Quat::from_rotation_z(0.7),
        };
        let core = surface(pose);
        assert_eq!(core.position, Vec3::new(1.0, 2.0, 3.0));
        assert!(
            (core.orientation
                - pose.orientation * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2))
            .length()
                < SLACK
        );
    }

    /// The core measures a plane's extent in its own X and Z, and OpenXR measures it in its X and Y - so the
    /// two numbers carry over as they are, which is the one thing that makes the extents worth checking.
    #[test]
    fn the_in_plane_x_axis_is_x_in_both() {
        let core = surface(wxr::Pose::IDENTITY);
        assert!((core.orientation * Vec3::X - Vec3::X).length() < SLACK);
        // And the in-plane axes stay at right angles: the rotation is not a shear.
        assert!(
            (core.orientation * Vec3::X)
                .dot(core.orientation * Vec3::Z)
                .abs()
                < SLACK
        );
    }

    /// A point in a surface turns with the frame the surface is in, so OpenXR's +Y is the core's -Z and X is
    /// the same axis in both. A contour read without the turn keeps its shape and lands mirrored across the
    /// plane's X axis.
    #[test]
    fn a_surface_point_turns_with_its_frame() {
        let core = surface_point(wxr::glam::Vec2::new(1.0, 2.0));
        assert!((core - wxr::glam::Vec2::new(1.0, -2.0)).length() < SLACK);
        assert!((surface_point(wxr::glam::Vec2::X) - wxr::glam::Vec2::X).length() < SLACK);
    }

    /// A space type the core has a word for survives the trip to OpenXR and back. The other direction is what
    /// turns a runtime's list into something a scene can pick from, so a type mapped one way and not the
    /// other is a space an app can ask for and never be told about.
    #[test]
    fn a_reference_space_type_comes_back_as_the_same_space() {
        for kind in [
            wxr::SpaceKind::Viewer,
            wxr::SpaceKind::Local,
            wxr::SpaceKind::LocalFloor,
            wxr::SpaceKind::BoundedFloor,
        ] {
            assert_eq!(space_kind(reference_space(kind)), Some(kind));
        }
        // Unbounded has no type of its own here: it is made from LOCAL, so the type maps back to that.
        assert_eq!(
            space_kind(reference_space(wxr::SpaceKind::Unbounded)),
            Some(wxr::SpaceKind::Local)
        );
        // A vendor's unbounded type is not the space this backend's Unbounded asks for.
        assert_eq!(space_kind(xr::ReferenceSpaceType::UNBOUNDED_MSFT), None);
    }
}
