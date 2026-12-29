//! What this session does when the core asks it something: the `wxr::Session` implementation.
//!
//! It is one `impl` and therefore one file - Rust allows a type one implementation of a trait - and it is
//! separated from the type it implements because the two are read for different reasons: the type and its
//! own methods are what this backend *is*, and this is every answer it gives.

use super::*;

impl wxr::Session for AppleSession {
    type Image = FrameImage;
    /// No depth to hand over: a `CompositorServices` drawable has a depth buffer, but it is the one being
    /// *drawn into* rather than a measurement of the room.
    type EnvironmentDepth = ();

    fn presentation(&self) -> wxr::Presentation {
        wxr::Presentation::Composited
    }

    fn state(&self) -> wxr::State {
        self.layer_state().0
    }

    fn visibility(&self) -> wxr::Visibility {
        self.layer_state().1
    }

    fn device_fit(&mut self) -> wxr::DeviceFit {
        self.arkit
            .as_ref()
            .map_or(wxr::DeviceFit::Unknown, ArKit::device_fit)
    }

    fn features(&self) -> wxr::Features {
        self.features_impl()
    }

    fn set_foveation(&mut self, level: f32) {
        self.foveation_impl(level)
    }

    /// Whether the platform let this session have `feature`, which here is ARKit's authorization for the
    /// provider that serves it - and the reason `features` can lose a bit after the query answers: a wearer
    /// who refused the room leaves a provider up that never reports anything. A capability no provider serves
    /// answers `Granted`, because there is nothing to refuse for something that is not here.
    fn authorization(&mut self, feature: wxr::Features) -> wxr::Authorization {
        self.arkit
            .as_ref()
            .map_or(wxr::Authorization::Granted, |arkit| {
                arkit.authorization(feature)
            })
    }

    fn poll(&mut self) -> Option<wxr::Event> {
        // The press edges the last `inputs` produced come first: they are this crate's own, and waiting for
        // the layer to have another state to report would be a delay with no cause.
        if let Some(event) = self.controllers.poll() {
            return Some(event);
        }
        let (state, visibility) = self.layer_state();
        if state != self.reported.0 {
            self.reported.0 = state;
            return Some(wxr::Event::StateChanged(state));
        }
        // The layer being invalidated is the session being gone, and that is `Lost` once, after the state
        // that said it was over. A visibility read after that is not news: an ended session has no display
        // to be hidden from, and the other two backends stop before reading one.
        if state == wxr::State::Ended {
            if self.lost {
                return None;
            }
            self.lost = true;
            return Some(wxr::Event::Lost);
        }
        if visibility != self.reported.1 {
            self.reported.1 = visibility;
            return Some(wxr::Event::VisibilityChanged(visibility));
        }
        if self.inputs_changed {
            self.inputs_changed = false;
            return Some(wxr::Event::InputsChanged);
        }
        None
    }

    fn blend(&self) -> wxr::Blend {
        self.blend
    }

    /// The near and far planes the scene draws with: the depth buffer this compositor hands over is only
    /// useful to it if it knows what the values mean, and reprojection moves pixels with them.
    fn set_depth_range(&mut self, range: wxr::DepthRange) {
        self.depth_range = Some(range);
    }

    /// The pair the last drawable was using, read back from it at `begin` - which is the app's when it set
    /// one and the layer configuration's otherwise. Before the first frame the app's request is the best
    /// answer there is, and before that `None`.
    fn depth_range(&self) -> Option<wxr::DepthRange> {
        self.depth_in_force.or(self.depth_range)
    }

    fn set_render_quality(&mut self, level: f32) {
        self.set_render_quality_impl(level);
    }

    fn set_frame_repeat(&mut self, count: u32) {
        self.set_frame_repeat_impl(count);
    }

    fn images(&self) -> wxr::ImageMeta {
        // The texture is the truth about itself: the layer's configuration is what the app *asked* for, and
        // the compositor is free to hand back something else - so the format, the size and the layer count are
        // read off the thing that will actually be drawn into, when there is one.
        // Before a frame there is only the configuration, and answering with its format rather than with
        // `Unknown` is what lets a caller build its renderer up front. The extent is a frame's to know and is
        // left at zero until then; nothing draws into it before a drawable says how big it is.
        let Some(image) = self.textures.first() else {
            return wxr::ImageMeta {
                format: self.configured,
                ..Default::default()
            };
        };
        image_meta(&image.color)
    }

    /// The meta of the texture at `index`, read off that texture rather than off the first one: the
    /// drawable may dedicate a texture to each eye, and each is the truth about its own format, extent
    /// and layer count. Before the first frame there are no textures to read and only index zero has the
    /// configuration's format as its answer, because no drawable has said how many images there will be.
    fn image_meta(&self, index: usize) -> Option<wxr::ImageMeta> {
        match self.textures.get(index) {
            Some(image) => Some(image_meta(&image.color)),
            None if index == 0 => Some(self.images()),
            None => None,
        }
    }

    fn image_count(&self) -> usize {
        // A compositor may dedicate a texture to each view or layer the views in one; the drawable's
        // texture count is the number either way, and a view's texture map is what says which is which.
        self.textures.len()
    }

    fn image(&self, index: usize) -> Option<&Self::Image> {
        self.textures.get(index)
    }

    /// The spaces this platform has, which `spaces` says how to make and why a floor is not one.
    fn space(&mut self, kind: wxr::SpaceKind) -> Result<wxr::ReferenceSpace, wxr::Error> {
        let tracked = self
            .arkit
            .as_ref()
            .is_some_and(|arkit| arkit.is_world_tracked());
        spaces::make(&mut self.spaces, kind, tracked)
    }

    /// The same two spaces, so a scene can pick one without asking and reading the no.
    fn space_kinds(&self, out: &mut Vec<wxr::SpaceKind>) -> Result<(), wxr::Error> {
        let tracked = self
            .arkit
            .as_ref()
            .is_some_and(|arkit| arkit.is_world_tracked());
        spaces::kinds(tracked, out);
        Ok(())
    }

    fn offset_space(
        &mut self,
        base: wxr::ReferenceSpace,
        offset: wxr::Pose,
    ) -> Result<wxr::ReferenceSpace, wxr::Error> {
        let Some((kind, inside)) = self.spaces.get(base.id() as usize).copied() else {
            return Err(wxr::Error::NoSpace(base.kind));
        };
        if kind != base.kind {
            return Err(wxr::Error::NoSpace(base.kind));
        }
        self.spaces.push((kind, inside.then(offset)));
        Ok(wxr::ReferenceSpace::new(
            kind,
            (self.spaces.len() - 1) as u32,
        ))
    }

    fn locate(
        &mut self,
        space: wxr::ReferenceSpace,
        base: wxr::ReferenceSpace,
    ) -> Result<Option<wxr::TrackedPose>, wxr::Error> {
        self.locate_impl(space, base)
    }

    /// Taking the compositor's next frame and reading its views: `frame` keeps it, and the ordering there is
    /// the compositor's requirement rather than this backend's policy.
    fn begin(&mut self, now: Duration, out: &mut wxr::Frame) -> Result<(), wxr::Error> {
        self.begin_impl(now, out)
    }

    fn views(
        &mut self,
        space: wxr::ReferenceSpace,
        out: &mut wxr::Frame,
    ) -> Result<(), wxr::Error> {
        self.views_impl(space, out)
    }

    fn inputs(
        &mut self,
        space: wxr::ReferenceSpace,
        out: &mut Vec<wxr::InputSource>,
    ) -> Result<(), wxr::Error> {
        self.inputs_impl(space, out)
    }

    /// A hand's skeleton, which is ARKit's joints at this frame's poses. A source whose
    /// [`wxr::InputSource::hand`] was false has no skeleton, and asking anyway is an empty hand rather than an
    /// error - the core says to ask first, and a caller that did not can live with the answer.
    fn hand(
        &mut self,
        source: wxr::InputId,
        space: wxr::ReferenceSpace,
        out: &mut wxr::Hand,
    ) -> Result<(), wxr::Error> {
        self.hand_impl(source, space, out)
    }

    /// A device's product category, which is the name GameController gives it: a pad is a `GCController` and
    /// a stylus a `GCStylus`, and it is what an app switches on to draw the right picture; a hand has none.
    fn profiles(&mut self, source: wxr::InputId, out: &mut Vec<String>) -> Result<(), wxr::Error> {
        self.controllers.profiles(source, out);
        Ok(())
    }

    /// ARKit's name for the accessory behind a controller, which is the one display name this platform has -
    /// the product category above names a model, and this is what the system calls the thing. A hand has
    /// none, being a left or a right, and a device ARKit never loaded an accessory for has none either.
    fn input_source_name(&self, source: wxr::InputId) -> Option<String> {
        let device = self.controllers.device_address(source)?;
        let name = self.arkit.as_ref()?.accessory_name(device)?;
        Some(name.to_owned())
    }

    /// A buzz on a device, which is a Core Haptics pattern played on an engine for it. A source with no
    /// actuator - every hand, and a device GameController says has none - is `Unsupported` rather than a
    /// quiet nothing, the answer `InputSource::haptics` lets a caller avoid asking for; `play_pcm` is not
    /// here and never will be, because Apple's haptics are patterns rather than waveforms.
    fn pulse(
        &mut self,
        source: wxr::InputId,
        intensity: f32,
        duration: Duration,
    ) -> Result<(), wxr::Error> {
        self.controllers.pulse(source, intensity, duration)
    }

    /// The buzz taken back, which is the retained player's `stopAtTime:`.
    fn stop_pulse(&mut self, source: wxr::InputId) -> Result<(), wxr::Error> {
        self.controllers.stop(source)
    }

    fn planes(
        &mut self,
        space: wxr::ReferenceSpace,
        out: &mut Vec<wxr::Plane>,
    ) -> Result<(), wxr::Error> {
        // As `inputs`: the surfaces this frame, not the ones from every frame before it.
        out.clear();
        // The space before ARKit: a handle this session did not hand out is refused whether or not there is a
        // room to bring it to, and a session with no room still answers with no planes for its own space.
        if !self.has_space(space) {
            return Err(wxr::Error::NoSpace(space.kind));
        }
        let Some(arkit) = &self.arkit else {
            return Ok(());
        };
        // ARKit reports planes in the session's own origin, which is this backend's `Local`; a caller asking
        // for another space gets them brought over, the same way the views are.
        let space_from_world = wxr_render::pose_from_transform(self.space_from_world(space));
        out.extend(arkit.planes().into_iter().map(|mut plane| {
            plane.pose = space_from_world.then(plane.pose);
            plane
        }));
        Ok(())
    }

    fn meshes(
        &mut self,
        space: wxr::ReferenceSpace,
        out: &mut Vec<wxr::Mesh>,
    ) -> Result<(), wxr::Error> {
        // And the same for the room's triangles: a mesh copied from this frame is the only one that is still
        // where ARKit says it is.
        out.clear();
        // The space first, for the reason `planes` gives.
        if !self.has_space(space) {
            return Err(wxr::Error::NoSpace(space.kind));
        }
        let Some(arkit) = &self.arkit else {
            return Ok(());
        };
        // The same space the planes are brought to, and for the same reason: ARKit traces in the session's
        // own origin, which is this backend's `Local`, so a caller asking for another space gets the meshes
        // brought over rather than a refusal.
        let space_from_world = wxr_render::pose_from_transform(self.space_from_world(space));
        out.extend(arkit.meshes().into_iter().map(|mut mesh| {
            mesh.pose = space_from_world.then(mesh.pose);
            mesh
        }));
        Ok(())
    }

    /// A ray into the room, which ARKit does not cast itself - so this is the room's own geometry, read the
    /// way `meshes` and `planes` read it and asked where the ray meets it. See [`ArKit::cast`].
    ///
    /// A space this session did not hand out is refused first, then a session with none of the shapes asked
    /// for, and only then a ray that names no direction - the same order OpenXR's raycaster answers in.
    fn hit_test_source(
        &mut self,
        space: wxr::ReferenceSpace,
        kinds: wxr::HitTestKinds,
        ray: Option<wxr::Ray>,
    ) -> Result<wxr::HitTestSource, wxr::Error> {
        self.hit_test_source_impl(space, kinds, ray)
    }

    /// Where that ray lands this frame, in the space given - one hit, the nearest surface. WebXR's
    /// `getHitTestResults` is a list, and this backend has at most one thing to put in it because a ray meets
    /// the room once, unless the room has two surfaces in the same place.
    fn hits(
        &mut self,
        source: wxr::HitTestSource,
        space: wxr::ReferenceSpace,
        out: &mut Vec<wxr::Hit>,
    ) -> Result<(), wxr::Error> {
        self.hits_impl(source, space, out)
    }

    /// Let a source go. The slot is emptied and `hits` on it answers an empty list, which is the core's shape
    /// for a released source; there is nothing else to tell ARKit, which never heard of it.
    fn release_hit_test_source(&mut self, source: wxr::HitTestSource) {
        self.hits.release(source);
    }

    /// A probe of the room's light, which is the provider being up rather than a promise of a picture: the
    /// photograph is what is asynchronous, so asking for the estimate right after is the no-intensity one.
    fn light_probe(&mut self) -> Result<wxr::LightProbe, wxr::Error> {
        if self.arkit.as_ref().is_some_and(ArKit::has_light) {
            self.light_probe = true;
            return Ok(wxr::LightProbe::new(0));
        }
        Err(wxr::Error::Unsupported("light estimation".into()))
    }

    /// What the room's light is this frame, which is ARKit's last photograph as the core's harmonics.
    ///
    /// A handle this session did not hand out gets the no-estimate answer rather than the room's light: the
    /// handle names the probe, and this session never made that one - the answer WebXR gives an id outside
    /// its list.
    fn light(
        &mut self,
        probe: wxr::LightProbe,
        out: &mut wxr::LightEstimate,
    ) -> Result<(), wxr::Error> {
        let known = self.light_probe && probe.id() == 0;
        *out = self
            .arkit
            .as_ref()
            .filter(|_| known)
            .and_then(ArKit::light)
            .unwrap_or_default();
        Ok(())
    }

    /// Where the light probe's own space is, in `space`: ARKit's environment probe anchor, made relative to
    /// the space the caller asked about. The estimate is in the anchor's own space - its texture is a cube
    /// around it - so this is the transform that turns the estimate's direction into a scene's. A session with
    /// no photograph has no anchor, and a handle this session did not hand out has neither.
    fn light_probe_pose(
        &mut self,
        probe: wxr::LightProbe,
        space: wxr::ReferenceSpace,
    ) -> Option<wxr::Pose> {
        if !self.light_probe || probe.id() != 0 || !self.has_space(space) {
            return None;
        }
        let probe = self.arkit.as_ref()?.light_probe_pose()?;
        let (_, orientation, position) = (self.space_from_world(space)
            * Mat4::from(probe.transform()))
        .to_scale_rotation_translation();
        Some(wxr::Pose {
            position,
            orientation,
        })
    }

    fn anchor(
        &mut self,
        space: wxr::ReferenceSpace,
        pose: wxr::Pose,
    ) -> Result<wxr::Anchor, wxr::Error> {
        // The space first, as every other entry that takes one does - and as the other backends now do.
        // A handle this session did not hand out is not one to build a world transform from, whether or not
        // anchors are available; answering `Unsupported` for it would make the answer depend on the feature.
        if !self.has_space(space) {
            return Err(wxr::Error::NoSpace(space.kind));
        }
        if self.arkit.is_none() {
            return Err(wxr::Error::Unsupported("anchors".into()));
        }
        // The anchor's place is asked for in `space`; ARKit takes one in the session's origin, which this
        // backend's `Local` is - so the space's own transform is composed in front.
        let world_from_anchor = self.world_from_space(space) * Mat4::from(pose.transform());
        self.arkit
            .as_mut()
            .and_then(|arkit| arkit.add_anchor(world_from_anchor))
            .ok_or_else(|| wxr::Error::Unsupported("anchors".into()))
    }

    fn anchor_pose(
        &mut self,
        anchor: wxr::Anchor,
        space: wxr::ReferenceSpace,
    ) -> Result<Option<wxr::Pose>, wxr::Error> {
        // The space first, for the reason `planes` gives.
        if !self.has_space(space) {
            return Err(wxr::Error::NoSpace(space.kind));
        }
        let Some(arkit) = self.arkit.as_mut() else {
            return Ok(None);
        };
        let Some(world) = arkit.anchor_pose(anchor) else {
            return Ok(None);
        };
        let space_from_world = wxr_render::pose_from_transform(self.space_from_world(space));
        Ok(Some(
            space_from_world.then(wxr_render::pose_from_transform(world)),
        ))
    }

    fn release_anchor(&mut self, anchor: wxr::Anchor) {
        if let Some(arkit) = self.arkit.as_mut() {
            arkit.release_anchor(anchor);
        }
    }

    fn anchor_id(&mut self, anchor: wxr::Anchor) -> Option<wxr::AnchorId> {
        self.arkit.as_mut()?.anchor_id(anchor)
    }

    /// A handle for a place ARKit kept under a name from an earlier run, rather than an `ARWorldMap`: a world
    /// anchor it has accepted persists across restarts until removed, and `copy_all_world_anchors` lists them.
    /// The handle arrives before the place does, like every anchor here: `anchor_pose` is `None` until then.
    fn restore_anchor(&mut self, id: wxr::AnchorId) -> Result<wxr::Anchor, wxr::Error> {
        self.arkit
            .as_mut()
            .and_then(|arkit| arkit.restore_anchor(id))
            .ok_or_else(unsupported_restore)
    }

    fn persistent_anchor_ids(&mut self, out: &mut Vec<wxr::AnchorId>) -> Result<(), wxr::Error> {
        out.clear();
        let Some(arkit) = self.arkit.as_mut() else {
            return Err(unsupported_restore());
        };
        arkit
            .persistent_ids(out)
            .then_some(())
            .ok_or_else(unsupported_restore)
    }

    /// Forget a name for good, which ARKit takes by identifier: made whether or not ARKit still has it, as the
    /// core treats a name the runtime does not have as a no-op rather than an error.
    fn delete_persistent_anchor(&mut self, id: wxr::AnchorId) -> Result<(), wxr::Error> {
        let Some(arkit) = self.arkit.as_mut() else {
            return Err(unsupported_restore());
        };
        if arkit.delete_persistent_anchor(id) {
            Ok(())
        } else {
            Err(unsupported_restore())
        }
    }

    fn end(&mut self, frame: &mut wxr::Frame) -> Result<(), wxr::Error> {
        self.end_impl(frame)
    }

    /// The app is finished: stop ARKit's providers. The compositor's layer is the app's own immersive space,
    /// so this backend does not invalidate it - but an ended session is not one to ask for another frame.
    fn request_exit(&mut self) -> Result<(), wxr::Error> {
        self.request_exit_impl()
    }
}

/// What a colour texture says about itself, in the core's terms. Read from the texture rather than
/// from the layer's configuration because the compositor may hand back a different format or size
/// than the app asked for.
fn image_meta(texture: &ProtocolObject<dyn MTLTexture>) -> wxr::ImageMeta {
    wxr::ImageMeta {
        format: color_format(texture.pixelFormat()),
        extent: wxr::Extent2d::new(texture.width() as u32, texture.height() as u32),
        layers: texture.arrayLength() as u32,
    }
}

/// Why this session cannot answer a question about a name from an earlier run: ARKit keeps world anchors
/// between sessions, but only a world-tracking provider can list or forget them.
fn unsupported_restore() -> wxr::Error {
    wxr::Error::Unsupported(
        "a place kept from an earlier session: this session has no ARKit world tracking".into(),
    )
}
