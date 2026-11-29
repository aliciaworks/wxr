//! The reference spaces this session can make.
//!
//! Delegated from `wxr::Session`, which gets one implementation per type: the bodies live here and the
//! trait is the list of what is answered.

use super::*;

impl OpenXrSession {
    pub(super) fn space_impl(
        &mut self,
        kind: wxr::SpaceKind,
    ) -> Result<wxr::ReferenceSpace, wxr::Error> {
        let space = self
            .session
            .create_reference_space(reference_space(kind), xr::Posef::IDENTITY)
            .map_err(|_| wxr::Error::NoSpace(kind))?;
        self.spaces.push(space);
        self.kinds.push(kind);
        self.offsets.push(wxr::Pose::IDENTITY);
        Ok(wxr::ReferenceSpace::new(
            kind,
            (self.spaces.len() - 1) as u32,
        ))
    }

    /// The reference spaces this session can make, from `xrEnumerateReferenceSpaces`.
    ///
    /// The runtime's list is of types, and `Unbounded` is not one of them: this backend makes one out of
    /// `LOCAL`, so a session that has `LOCAL` has unbounded too and lists it beside it. A type this core has
    /// no word for is left out rather than mapped onto a neighbour.
    pub(super) fn space_kinds_impl(&self, out: &mut Vec<wxr::SpaceKind>) -> Result<(), wxr::Error> {
        out.clear();
        let types = self
            .session
            .enumerate_reference_spaces()
            .map_err(|error| Error::runtime("enumerate the reference spaces", error))?;
        for kind in types.iter().filter_map(|kind| space_kind(*kind)) {
            out.push(kind);
        }
        if out.contains(&wxr::SpaceKind::Local) {
            out.push(wxr::SpaceKind::Unbounded);
        }
        Ok(())
    }
}

impl OpenXrSession {
    /// The index a handle names, when this session is the one that handed it out.
    ///
    /// Both halves of a handle have to agree: the id is this session's index into its own list and the kind
    /// is public on the handle, so an id past the end is another session's space and a kind changed since it
    /// was made is not the space at that id. Every entry that takes a space goes through here, which is what
    /// makes a handle from another session `NoSpace` whichever call it reached rather than only in the two
    /// calls that happen to look at the kind as well.
    pub(super) fn space_index(&self, space: wxr::ReferenceSpace) -> Option<usize> {
        owns(&self.kinds, space).then(|| space.id() as usize)
    }

    /// The runtime space a handle names, when this session is the one that handed it out.
    pub(super) fn reference(&self, space: wxr::ReferenceSpace) -> Option<&xr::Space> {
        self.spaces.get(self.space_index(space)?)
    }

    pub(super) fn offset_space_impl(
        &mut self,
        base: wxr::ReferenceSpace,
        offset: wxr::Pose,
    ) -> Result<wxr::ReferenceSpace, wxr::Error> {
        if self.reference(base).is_none() {
            return Err(wxr::Error::NoSpace(base.kind));
        }
        // A reference space here is a type and a pose inside it, so an offset of one is that pose composed with
        // this one - and the result is a space of the same type, which is what keeps it tracking the room.
        let inside = self.offsets[base.id() as usize].then(offset);
        let space = self
            .session
            .create_reference_space(reference_space(base.kind), posef(inside))
            .map_err(|_| wxr::Error::NoSpace(base.kind))?;
        self.spaces.push(space);
        self.kinds.push(base.kind);
        self.offsets.push(inside);
        Ok(wxr::ReferenceSpace::new(
            base.kind,
            (self.spaces.len() - 1) as u32,
        ))
    }

    /// Where one space is seen from another, which is `xrLocateSpace` with the speed beside it.
    ///
    /// Both handles are checked before the runtime is asked anything: a space this session never made is
    /// `NoSpace`, which is a different answer from a pair it did make that the runtime cannot place just now.
    /// `relate` asks for the location and the velocity in one call, which is what a reprojecting renderer wants
    /// and what this being one call makes cheap.
    pub(super) fn locate_impl(
        &mut self,
        space: wxr::ReferenceSpace,
        base: wxr::ReferenceSpace,
    ) -> Result<Option<wxr::TrackedPose>, wxr::Error> {
        let Some(space) = self.reference(space) else {
            return Err(wxr::Error::NoSpace(space.kind));
        };
        let Some(base) = self.reference(base) else {
            return Err(wxr::Error::NoSpace(base.kind));
        };
        let (location, velocity) = space
            .relate(base, self.predicted)
            .map_err(|error| wxr::Error::Present(format!("{error:?}").into()))?;
        if !is_located(location.location_flags) {
            return Ok(None);
        }
        Ok(Some(wxr::TrackedPose {
            pose: pose(location.pose),
            motion: crate::motion(&velocity),
            // OpenXR separates "valid" from "tracked": a position that is valid but not tracked is the
            // runtime's estimate, which is WebXR's `emulatedPosition` by another name.
            emulated_position: !location
                .location_flags
                .contains(xr::SpaceLocationFlags::POSITION_TRACKED),
        }))
    }
}

impl OpenXrSession {
    /// The boundary of a bounded space, as the rectangle OpenXR knows.
    ///
    /// The two platforms describe a boundary differently and the core takes the wider of the two: WebXR gives
    /// an outline of points, OpenXR gives one width and one depth because the room it is tracking is a
    /// rectangle - so the four corners are written out here to be the outline the core's type asks for. A
    /// caller that wanted the polygon loses nothing, since a rectangle is what the runtime had.
    ///
    /// `BoundedFloor` is the only kind that has one - it is the space `STAGE` became, whose whole definition
    /// includes the boundary - so any other kind is an outline with no points, and a stage the user has not
    /// walked a room for is the same. Neither is an error: a floor with no wall drawn around it is a floor.
    pub(super) fn bounds_impl(
        &mut self,
        space: wxr::ReferenceSpace,
        out: &mut Vec<wxr::glam::Vec2>,
    ) -> Result<(), wxr::Error> {
        out.clear();
        // A space this session never handed out has no boundary to ask about, and asking the runtime about one
        // it does not know is a fault rather than an empty answer. Both halves are checked before the kind is:
        // a handle with a kind this session did not give it is foreign whether or not that kind has a wall.
        if self.space_index(space).is_none() {
            return Err(wxr::Error::NoSpace(space.kind));
        }
        if space.kind != wxr::SpaceKind::BoundedFloor {
            return Ok(());
        }

        // `xrGetReferenceSpaceBoundsRect`, which answers `SPACE_BOUNDS_UNAVAILABLE` as a `None` - the runtime
        // is willing and has nothing, which is the same shape as the other two cases above.
        let Some(bounds) = self
            .session
            .reference_space_bounds_rect(xr::ReferenceSpaceType::STAGE)
            .map_err(|error| wxr::Error::Present(format!("{error:?}").into()))?
        else {
            return Ok(());
        };

        // The runtime's rectangle is in `STAGE`, which is the base kind an offset space is made from. The
        // core asks for the boundary in the space it was handed, so the corners are taken back through the
        // pose that made that space - otherwise an app that offset its floor would get the room's rectangle
        // drawn as if the offset had never happened.
        let inside = self
            .offsets
            .get(space.id() as usize)
            .copied()
            .unwrap_or_default();
        out.extend(corners(inside, bounds.width, bounds.height));
        Ok(())
    }
}

/// Whether a session made `space`, which needs both halves of the handle to agree.
///
/// The id is the session's index into its own list and the kind is public on the handle, so an id past the end
/// is another session's space and a kind changed since it was made is not the space at that id. Answering for
/// either would put a caller in a space the runtime never gave them.
fn owns(kinds: &[wxr::SpaceKind], space: wxr::ReferenceSpace) -> bool {
    kinds
        .get(space.id() as usize)
        .is_some_and(|kind| *kind == space.kind)
}

/// The handles a reference-space change moves.
///
/// OpenXR announces a recenter by the *type* of reference space, while the core's [`wxr::Event::Reset`] names
/// the handle an app holds - so the type is matched against every space this session made. An offset space was
/// made with its base's type, so it is included: the pose it was offset by does not change, but every pose
/// asked of it is measured from an origin that moved. `Unbounded` is `LOCAL` here (see [`reference_space`]), so
/// a local recenter names both, which is right - on this platform they are the same space.
pub(super) fn resets_for<'a>(
    kinds: &'a [wxr::SpaceKind],
    changed: xr::ReferenceSpaceType,
) -> impl Iterator<Item = wxr::ReferenceSpace> + 'a {
    kinds
        .iter()
        .enumerate()
        .filter(move |(_, kind)| reference_space(**kind) == changed)
        .map(|(id, kind)| wxr::ReferenceSpace::new(*kind, id as u32))
}

/// Whether a runtime stands behind the place it reported.
///
/// Both halves of the pose have to be valid, and the `_TRACKED` bits are deliberately not asked for: they say
/// whether tracking is *active*, and a valid pose that is momentarily untracked is still a place the runtime
/// stands behind - the difference between a frame that lost sight of the wall and one that cannot say at all.
pub(super) fn is_located(flags: openxr_sys::SpaceLocationFlags) -> bool {
    use openxr_sys::SpaceLocationFlags as Bits;
    flags.contains(Bits::POSITION_VALID) && flags.contains(Bits::ORIENTATION_VALID)
}

/// The four corners of a `width` by `height` rectangle, in `space`.
///
/// The runtime says `STAGE`'s boundary by its size, centred on `STAGE`'s origin; `space` is an offset of
/// that origin, so a corner is `space` taken back to `STAGE` before it is read. Walked anticlockwise seen
/// from above, which is the winding WebXR hands over for the same room.
fn corners(space: wxr::Pose, width: f32, height: f32) -> [wxr::glam::Vec2; 4] {
    let back = space.transform().inverse();
    let half = (width * 0.5, height * 0.5);
    [
        (-half.0, -half.1),
        (half.0, -half.1),
        (half.0, half.1),
        (-half.0, half.1),
    ]
    .map(|(x, z)| {
        let point = back.transform_point3(wxr::glam::Vec3::new(x, 0.0, z));
        wxr::glam::Vec2::new(point.x, point.z)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wxr::glam::{Quat, Vec2, Vec3};

    #[test]
    fn a_plain_floor_keeps_the_runtime_corners() {
        // The common case is the base space itself, and then there is nothing to undo: a four by two room
        // is its four corners and no arithmetic worth getting wrong.
        let got = corners(wxr::Pose::IDENTITY, 4.0, 2.0);
        assert_eq!(
            got,
            [
                Vec2::new(-2.0, -1.0),
                Vec2::new(2.0, -1.0),
                Vec2::new(2.0, 1.0),
                Vec2::new(-2.0, 1.0),
            ]
        );
    }

    /// Both halves of a handle are the session's: the id is inside its list, and the kind is the one the
    /// session recorded there. Either one changed is a handle from somewhere else.
    #[test]
    fn a_space_needs_its_own_id_and_its_own_kind() {
        let kinds = [wxr::SpaceKind::Local];
        assert!(owns(
            &kinds,
            wxr::ReferenceSpace::new(wxr::SpaceKind::Local, 0)
        ));
        assert!(
            !owns(&kinds, wxr::ReferenceSpace::new(wxr::SpaceKind::Viewer, 0)),
            "the kind is public on the handle, so a caller can say one this session never made"
        );
        assert!(
            !owns(&kinds, wxr::ReferenceSpace::new(wxr::SpaceKind::Local, 1)),
            "an id past the end belongs to some other session"
        );
    }

    #[test]
    fn a_change_names_every_space_of_its_type() {
        // OpenXR announces a recenter by type and the core's event names a handle. Both kinds that this
        // platform answers with `LOCAL` are the same runtime space, so a local recenter moves both - and the
        // offset `Local` is a separate handle that moves with the kind it was made from.
        let kinds = [
            wxr::SpaceKind::Local,
            wxr::SpaceKind::BoundedFloor,
            wxr::SpaceKind::Unbounded,
            wxr::SpaceKind::Local,
        ];
        let local: Vec<_> = resets_for(&kinds, xr::ReferenceSpaceType::LOCAL).collect();
        assert_eq!(
            local,
            vec![
                wxr::ReferenceSpace::new(wxr::SpaceKind::Local, 0),
                wxr::ReferenceSpace::new(wxr::SpaceKind::Unbounded, 2),
                wxr::ReferenceSpace::new(wxr::SpaceKind::Local, 3),
            ]
        );
        assert_eq!(
            resets_for(&kinds, xr::ReferenceSpaceType::STAGE).collect::<Vec<_>>(),
            vec![wxr::ReferenceSpace::new(wxr::SpaceKind::BoundedFloor, 1)]
        );
        assert!(
            resets_for(&kinds, xr::ReferenceSpaceType::VIEW)
                .next()
                .is_none(),
            "a kind no space was made in is nothing this session can pass on"
        );
    }

    #[test]
    fn an_offset_floor_moves_the_boundary_with_it() {
        // A space a metre along `x` is where the wearer put it; the room has not moved, so the room's
        // corner a metre behind that origin is at -2 and not at -1.
        let space = wxr::Pose {
            position: Vec3::new(1.0, 0.0, 0.0),
            orientation: Quat::IDENTITY,
        };
        let got = corners(space, 2.0, 2.0);
        assert!(got[0].abs_diff_eq(Vec2::new(-2.0, -1.0), 1e-6));
        assert!(got[1].abs_diff_eq(Vec2::new(0.0, -1.0), 1e-6));
    }
}
