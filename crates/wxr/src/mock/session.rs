//! What a session is, on a machine that has no runtime to ask.
//!
//! The bodies of `MockSession`'s `Session` implementation, which is the longest single thing the mock does
//! and the part a test reads the least: a test asks what a session *answered*, and the answers a test can
//! check are the ones in `accessors`. This is the shape they answer with.

use super::*;

impl MockSession {
    /// Whether this session handed out the handle, which is both halves of it: an id in the list, and the kind
    /// that id was made as. The id is an index and the kind is public, so a caller can hold either half of a
    /// handle that was never this session's.
    fn has_space(&self, space: ReferenceSpace) -> bool {
        self.spaces.get(space.id() as usize).map(|(kind, _)| *kind) == Some(space.kind)
    }
}

impl Session for MockSession {
    type Image = u32;
    type EnvironmentDepth = ();

    fn presentation(&self) -> Presentation {
        Presentation::Composited
    }

    fn state(&self) -> State {
        self.state
    }

    fn visibility(&self) -> Visibility {
        self.visibility
    }

    fn features(&self) -> Features {
        // The floor is a session and nothing else. Two capabilities are asked for: a quad layer, and hands -
        // both are off by default, which is what makes each a thing to test against rather than an assumption.
        // Haptics and meshes are always there because the mock's controllers have actuators and its room has a
        // table: a caller that branches on a bit has something to branch into on the backend it develops
        // against, which is what testing needs.
        Features::HAPTICS
            .union(Features::MESH)
            .union(if self.quad_layers {
                Features::LAYER_QUAD
            } else {
                Features::NONE
            })
            .union(if self.hands {
                Features::HAND_TRACKING
            } else {
                Features::NONE
            })
            .union(if self.quad_views {
                Features::QUAD_VIEWS
            } else {
                Features::NONE
            })
    }

    fn quad_views(&self) -> Result<Vec<QuadView>, Error> {
        if !self.quad_views {
            return Err(Error::Unsupported("quad views".into()));
        }
        // The runtime's fixed order: the outer pair first, then the inner foveated pair. The rectangles are
        // the mock's own - the session's extent outside and half of it inside - because what a test checks
        // is the order and the flags, not the optics.
        let outer = self.extent;
        let inner = Extent2d::new(self.extent.width / 2, self.extent.height / 2);
        Ok(vec![
            QuadView {
                eye: Eye::Left,
                foveated: false,
                size: outer,
            },
            QuadView {
                eye: Eye::Right,
                foveated: false,
                size: outer,
            },
            QuadView {
                eye: Eye::Left,
                foveated: true,
                size: inner,
            },
            QuadView {
                eye: Eye::Right,
                foveated: true,
                size: inner,
            },
        ])
    }

    fn set_quad_views(&mut self, enabled: bool) -> Result<(), Error> {
        if enabled && !self.quad_views {
            return Err(Error::Unsupported("quad views".into()));
        }
        self.quad_rendering = enabled;
        Ok(())
    }

    fn foveated_rendering(&self) -> Result<bool, Error> {
        // A mock that says yes says the runtime is doing it: the floor answers `Unsupported`, and the flag
        // is what a test turns on to have a foveating runtime to draw against.
        if !self.foveated_rendering {
            return Err(Error::Unsupported("foveated rendering".into()));
        }
        Ok(true)
    }

    fn foveated_rendering_active(&self) -> Result<bool, Error> {
        if !self.foveated_rendering {
            return Err(Error::Unsupported("foveated rendering".into()));
        }
        // A mock's runtime tracks the wearer's eyes whenever it foveates: there is no gaze to lapse here,
        // so the flag is both halves of the story, and a test that wants the lapse asks a runtime that
        // says so.
        Ok(true)
    }

    fn quad_views_frame(&mut self, space: ReferenceSpace) -> Result<Vec<QuadViewFrame>, Error> {
        if !self.quad_views {
            return Err(Error::Unsupported("quad views".into()));
        }
        if !self.has_space(space) {
            return Err(Error::NoSpace(space.kind));
        }
        let origin = self.spaces[space.id() as usize].1;
        let outer =
            FieldOfView::symmetric(std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2);
        let inner = FieldOfView::symmetric(0.35, 0.4);
        let eyes = [Eye::Left, Eye::Right, Eye::Left, Eye::Right];
        Ok(eyes
            .into_iter()
            .enumerate()
            .map(|(index, eye)| QuadViewFrame {
                eye,
                foveated: index >= 2,
                // The same level eyes `views` gives, placed around the head: the one place a mock can be
                // exactly like a real runtime about where a view is.
                pose: Pose {
                    position: Vec3::new(
                        if eye == Eye::Left {
                            -IPD * 0.5
                        } else {
                            IPD * 0.5
                        },
                        0.0,
                        0.0,
                    ),
                    orientation: Quat::IDENTITY,
                }
                .relative_to(origin),
                fov: if index >= 2 { inner } else { outer },
            })
            .collect())
    }

    fn poll(&mut self) -> Option<Event> {
        let event = self.pending.pop_front()?;
        match event {
            Event::StateChanged(state) => self.state = state,
            Event::VisibilityChanged(visibility) => self.visibility = visibility,
            _ => {}
        }
        Some(event)
    }

    fn request_exit(&mut self) -> Result<(), Error> {
        // The ending is an event and not a state assigned here, because that is how every lifecycle change
        // reaches a caller: the session says it moved and the next `poll` reads the rung it moved to.
        self.pending.push_back(Event::StateChanged(State::Ended));
        Ok(())
    }

    fn images(&self) -> ImageMeta {
        ImageMeta {
            format: ColorFormat::Rgba8Srgb,
            extent: self.extent,
            // A layered target puts an eye in a layer; otherwise each eye is an image of its own. A quad
            // frame is the same answer at four times the scale: each view is an image of its own, and the
            // inner ones' smaller rectangles are what `views` gives their viewports.
            layers: if self.stereo && !self.quad_rendering {
                2
            } else {
                1
            },
        }
    }

    fn image_count(&self) -> usize {
        if self.quad_rendering {
            // A quad frame carries four images, one per view: the eyes are no longer array layers.
            self.quad_image_handles.len()
        } else {
            // One image either way: stereo is two layers of it, which is what makes `layers` worth reporting.
            1
        }
    }

    fn image_meta(&self, index: usize) -> Option<ImageMeta> {
        if self.quad_rendering {
            // The four are four rectangles: the outer pair at the session's extent, the inner pair at the
            // half they draw at - the same sizes `views` gives their viewports, so the mock's two halves
            // tell one story.
            if index >= self.quad_image_handles.len() {
                return None;
            }
            let extent = if index < 2 {
                self.extent
            } else {
                Extent2d::new(self.extent.width / 2, self.extent.height / 2)
            };
            return Some(ImageMeta {
                format: ColorFormat::Rgba8Srgb,
                extent,
                layers: 1,
            });
        }
        (index == 0).then(|| self.images())
    }

    fn image(&self, index: usize) -> Option<&Self::Image> {
        if self.quad_rendering {
            // Four, one per view, behind the same frame-open fact the stereo answer reads - and the guard
            // is explicit rather than `then_some`, which would evaluate the index before the frame-open
            // fact and panic on an index this session does not have.
            if !self.frame_open || index >= self.quad_image_handles.len() {
                return None;
            }
            return Some(&self.quad_image_handles[index]);
        }
        // The handle is the frame's, so a frame that is not being drawn has none - the same answer OpenXR
        // and WebXR give between `begin` and `end`, and the one a renderer that asks too early has to see.
        (self.frame_open && index == 0).then_some(&self.image)
    }

    fn layer(
        &mut self,
        space: ReferenceSpace,
        shape: LayerShape,
        pixels: Extent2d,
        options: LayerOptions,
    ) -> Result<Layer, Error> {
        // One shape, and the refusal is the interesting half: a mock that quietly made a cylinder would be a
        // mock that let a renderer ship code for a capability no session here has.
        if !self.quad_layers || !matches!(shape, LayerShape::Quad { .. }) {
            return Err(Error::Unsupported(
                format!("{} layers", shape.name()).into(),
            ));
        }
        if !self.has_space(space) {
            return Err(Error::NoSpace(space.kind));
        }
        self.layers.push(Some(MockLayer {
            shape,
            space,
            pose: Pose::IDENTITY,
            pixels,
            options,
            image: 0,
        }));
        Ok(Layer::new((self.layers.len() - 1) as u32))
    }

    fn layer_image(&mut self, layer: Layer) -> Option<(&Self::Image, LayerImage)> {
        // A layer's picture is acquired for a frame like the session's own, so there is none outside one.
        if !self.frame_open {
            return None;
        }
        let frames = self.frames;
        let slot = self.layers.get_mut(layer.id() as usize)?.as_mut()?;
        // Unlike the session's own image, this one carries its name as well: two layers are two pictures, and a
        // renderer handed the same handle for both would draw one of them twice.
        slot.image = (frames + layer.id() as u64) as u32;
        let image = &slot.image;
        let meta = ImageMeta {
            format: ColorFormat::Rgba8Srgb,
            extent: slot.pixels,
            // One: a quad is one picture for both eyes, which is the whole reason to hand it to a compositor.
            layers: 1,
        };
        Some((
            image,
            LayerImage {
                meta,
                viewport: Viewport {
                    width: meta.extent.width,
                    height: meta.extent.height,
                    ..Default::default()
                },
            },
        ))
    }

    fn set_layer_pose(&mut self, layer: Layer, pose: Pose) -> Result<(), Error> {
        let Some(slot) = self
            .layers
            .get_mut(layer.id() as usize)
            .and_then(Option::as_mut)
        else {
            return Err(Error::Unsupported("no such layer".into()));
        };
        slot.pose = pose;
        Ok(())
    }

    fn release_layer(&mut self, layer: Layer) {
        if let Some(slot) = self.layers.get_mut(layer.id() as usize) {
            *slot = None;
        }
    }

    /// The two kinds the mock can make, which are the two with a floor: it is one room with a floor and no
    /// other origin, so a scene that asks for a head or a drifting origin is told no. The list and `space` are
    /// the same rule, so a scene that picks from one is never refused by the other.
    fn space_kinds(&self, out: &mut Vec<SpaceKind>) -> Result<(), Error> {
        out.clear();
        out.extend([SpaceKind::LocalFloor, SpaceKind::BoundedFloor]);
        Ok(())
    }

    fn space(&mut self, kind: SpaceKind) -> Result<ReferenceSpace, Error> {
        if !kind.has_floor() {
            // The mock has no floor, and saying so is the behaviour worth testing: a core that silently got
            // a head origin where it asked for a floor would put the scene at eye height.
            return Err(Error::NoSpace(kind));
        }
        self.spaces.push((kind, Pose::IDENTITY));
        Ok(ReferenceSpace::new(kind, (self.spaces.len() - 1) as u32))
    }

    fn offset_space(
        &mut self,
        space: ReferenceSpace,
        offset: Pose,
    ) -> Result<ReferenceSpace, Error> {
        // The base still has to be one this session handed out, and the offset is composed with it: an offset
        // of an offset adds up, rather than becoming a second name for the origin.
        let Some((_, base)) = self.spaces.get(space.id() as usize).copied() else {
            return Err(Error::NoSpace(space.kind));
        };
        if !self.has_space(space) {
            return Err(Error::NoSpace(space.kind));
        }
        self.spaces.push((space.kind, base.then(offset)));
        Ok(ReferenceSpace::new(
            space.kind,
            (self.spaces.len() - 1) as u32,
        ))
    }

    fn locate(
        &mut self,
        space: ReferenceSpace,
        base: ReferenceSpace,
    ) -> Result<Option<TrackedPose>, Error> {
        // Both handles still have to be this session's. The answer is the offset between the two places,
        // which is identity for the ordinary spaces and real arithmetic for an offset one.
        for handle in [space, base] {
            if !self.has_space(handle) {
                return Err(Error::NoSpace(handle.kind));
            }
        }
        let pose = self.spaces[space.id() as usize].1;
        let base = self.spaces[base.id() as usize].1;
        Ok(Some(TrackedPose {
            pose: pose.relative_to(base),
            ..Default::default()
        }))
    }

    fn begin(&mut self, now: Duration, out: &mut Frame) -> Result<(), Error> {
        self.frames += 1;
        // An injected refusal, and the counter has already moved: a runtime that refused a frame did not
        // stop counting, and a retry - or the next frame - is the next number, which is what makes
        // fail-and-recover one test rather than two sessions.
        if self.fail_begin == Some(self.frames) {
            return Err(Error::Present("the runtime refused the frame".into()));
        }
        // Three, like a swapchain, so that an image is reused before long and a cached one would be visibly
        // the wrong one.
        self.image = (self.frames % 3) as u32;
        if self.quad_rendering {
            // Four distinct handles per frame, because a quad frame carries four images - and they change
            // every frame for the same reason the stereo one does.
            for (slot, handle) in self.quad_image_handles.iter_mut().enumerate() {
                *handle = (self.frames as u32) * 4 + slot as u32;
            }
        }
        out.predicted_display_time = now + PREDICTION;
        out.state = match self.state {
            // A session that is over is a loop to stop; one that is being asked for is a frame to wait for; and
            // one that is here draws exactly when it is being shown.
            State::Ended => FrameState::Exit,
            State::Connecting => FrameState::Wait,
            State::Ready => match self.visibility {
                Visibility::Hidden => FrameState::Wait,
                Visibility::Visible | Visibility::VisibleBlurred => FrameState::Render,
            },
        };
        self.frame_open = out.state == FrameState::Render;
        out.reset();
        Ok(())
    }

    fn views(&mut self, space: ReferenceSpace, out: &mut Frame) -> Result<(), Error> {
        // The last answer goes before the space is checked - eyes, head and speed at once, the same reset
        // `begin` does - so that a call that fails does not leave the caller drawing the last call's pair at a
        // head pose from a space this one refused, nor last call's head over no eyes.
        out.reset();
        if !self.has_space(space) {
            return Err(Error::NoSpace(space.kind));
        }
        // An injected refusal: the eyes are gone with the error, which is what a locate that failed looks
        // like from here - the frame is open, its other answers stand, and the next frame is the next one.
        if self.fail_views == Some(self.frames) {
            return Err(Error::Present("the runtime refused the views".into()));
        }
        // The head is between the eyes and the eyes are level with it, which is the one place a mock can be
        // exactly like a real runtime. Asking twice for one frame replaces the eyes rather than adding a
        // second pair to them: `views` fills the frame, and the caller's vector is the one a frame loop keeps.
        // The space decides where that head is: an offset space sees it at the inverse of its own offset.
        let origin = self.spaces[space.id() as usize].1;
        out.viewer = Pose::IDENTITY.relative_to(origin);
        let fov = FieldOfView::symmetric(std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2);
        let views = out.views_mut();
        if self.stereo && self.quad_rendering {
            // A granted quad request changes what `views` answers: the four in the configuration's order,
            // each naming its own image at layer zero - the eyes are separated by images here, not layers.
            // The eyes and the fovs are the ones `quad_views_frame` answers with, so the two halves of the
            // mock tell one story.
            let inner = Extent2d::new(self.extent.width / 2, self.extent.height / 2);
            let inner_fov = FieldOfView::symmetric(0.35, 0.4);
            let eyes = [Eye::Left, Eye::Right, Eye::Left, Eye::Right];
            for (index, eye) in eyes.into_iter().enumerate() {
                let foveated = index >= 2;
                let size = if foveated { inner } else { self.extent };
                views.push(View {
                    eye,
                    pose: Pose {
                        position: Vec3::new(
                            if eye == Eye::Left {
                                -IPD * 0.5
                            } else {
                                IPD * 0.5
                            },
                            0.0,
                            0.0,
                        ),
                        orientation: Quat::IDENTITY,
                    }
                    .relative_to(origin),
                    fov: if foveated { inner_fov } else { fov },
                    // The inner pair draws at the smaller rectangles their density is for.
                    viewport: Viewport {
                        width: size.width,
                        height: size.height,
                        ..Default::default()
                    },
                    image: index,
                    recommended_viewport_scale: None,
                    is_first_person_observer: false,
                    layer: 0,
                });
            }
        } else if self.stereo {
            views.push(View {
                eye: Eye::Left,
                pose: Pose {
                    position: Vec3::new(-IPD * 0.5, 0.0, 0.0),
                    orientation: Quat::IDENTITY,
                }
                .relative_to(origin),
                fov,
                viewport: Viewport {
                    width: self.extent.width,
                    height: self.extent.height,
                    ..Default::default()
                },
                image: 0,
                recommended_viewport_scale: None,
                is_first_person_observer: false,
                layer: 0,
            });
            views.push(View {
                eye: Eye::Right,
                pose: Pose {
                    position: Vec3::new(IPD * 0.5, 0.0, 0.0),
                    orientation: Quat::IDENTITY,
                }
                .relative_to(origin),
                fov,
                viewport: Viewport {
                    width: self.extent.width,
                    height: self.extent.height,
                    ..Default::default()
                },
                image: 0,
                recommended_viewport_scale: None,
                is_first_person_observer: false,
                layer: 1,
            });
        } else {
            views.push(View {
                eye: Eye::Mono,
                pose: Pose::IDENTITY.relative_to(origin),
                fov,
                viewport: Viewport {
                    width: self.extent.width,
                    height: self.extent.height,
                    ..Default::default()
                },
                image: 0,
                recommended_viewport_scale: None,
                is_first_person_observer: false,
                layer: 0,
            });
        }
        Ok(())
    }

    fn inputs(&mut self, space: ReferenceSpace, out: &mut Vec<InputSource>) -> Result<(), Error> {
        // The caller's vector is the frame loop's, so it holds the last frame's sources until this says
        // otherwise - and two sources a frame is a list that is mostly the past.
        out.clear();
        if !self.has_space(space) {
            return Err(Error::NoSpace(space.kind));
        }
        // Two controllers, because a mock's job is to be *a* session rather than a plausible one - and because
        // two is what makes an id worth having: an event has to be able to say which.
        let origin = self.spaces[space.id() as usize].1;
        for (id, handedness, x) in [
            (0u32, Handedness::Left, -0.2f32),
            (1u32, Handedness::Right, 0.2f32),
        ] {
            out.push(InputSource {
                id: InputId::new(id),
                handedness,
                target_ray_mode: TargetRayMode::TrackedPointer,
                // A mock's two sources are what the backend was told they are: hands when it was told to have
                // them, and controllers when it was not. A skeleton that is always there would be a mock that
                // lets a game ship code no floor-level session has.
                hand: self.hands,
                // And it can buzz, because a mock with no actuator would be a mock that cannot exercise the
                // two calls that send one - which is the whole reason the bit exists.
                haptics: true,
                // Nothing in a mock is drawn by the runtime, so every model is the app's.
                skip_rendering: false,
                // And nothing in a mock is a guess either: there is no tracking to estimate, so a mock that
                // claimed to be emulated would teach a game to distrust a pose it made itself.
                emulated_position: false,
                // And nothing in a mock moves at a speed: a pose with a made-up velocity would be a mock that
                // taught a game to believe one.
                motion: None,
                // And nothing here can be set down: a mock's source is a controller without an accessory
                // behind it, so whether a hand holds it is not a fact this session has.
                held: None,
                grip: Pose {
                    position: Vec3::new(x, 1.0, 0.0),
                    orientation: Quat::IDENTITY,
                }
                .relative_to(origin),
                aim: Pose {
                    position: Vec3::new(x, 1.0, -0.5),
                    orientation: Quat::IDENTITY,
                }
                .relative_to(origin),
                tracked: true,
                buttons: Buttons::default(),
                axes: Axes::default(),
            });
        }
        Ok(())
    }

    fn hand(
        &mut self,
        source: InputId,
        space: ReferenceSpace,
        out: &mut Hand,
    ) -> Result<(), Error> {
        // Asked for whoever said it had one, and recorded either way. A backend that asked a controller would
        // be a backend doing a round trip for an answer it already knew, and this is the call that shows it.
        self.hand_asks.push(source);
        out.clear();
        if !self.has_space(space) {
            return Err(Error::NoSpace(space.kind));
        }
        if !self.hands {
            return Ok(());
        }
        // An id outside the two `inputs` hands out is not a hand this session has: a controller's id, or a
        // number a caller kept from somewhere else. Every backend answers that with an empty hand rather
        // than a skeleton, so a mock that filled one would let code ship that asks the wrong source.
        if source.get() >= INPUT_COUNT {
            return Ok(());
        }
        // A wrist and a fingertip, two sides of a line: the smallest skeleton that has a direction, which is
        // what a caller drawing a finger has to be able to see. The left is on the left of the right, so that
        // two sources in one frame are two answers rather than one answer twice.
        let origin = self.spaces[space.id() as usize].1;
        let x = if source.get() == 0 { -0.2 } else { 0.2 };
        let joints = out.joints_mut();
        for joint in [HandJoint::Wrist, HandJoint::IndexFingerTip] {
            let ahead = if joint == HandJoint::Wrist {
                0.0
            } else {
                -0.08
            };
            joints[joint.index()] = Some(Joint {
                pose: Pose {
                    position: Vec3::new(x, 1.0, ahead),
                    orientation: Quat::IDENTITY,
                }
                .relative_to(origin),
                radius: if joint == HandJoint::Wrist {
                    0.05
                } else {
                    0.01
                },
            });
        }
        Ok(())
    }

    fn meshes(&mut self, space: ReferenceSpace, out: &mut Vec<Mesh>) -> Result<(), Error> {
        // One flat square a metre across, a metre up: a mock's room is the smallest thing that has the shape
        // of one - triangles, a place, and a label - so a caller that reads meshes has something to read on
        // the backend it is developed against.
        out.clear();
        if !self.has_space(space) {
            return Err(Error::NoSpace(space.kind));
        }
        let half = 0.5;
        let origin = self.spaces[space.id() as usize].1;
        out.push(Mesh {
            id: 0,
            pose: Pose {
                position: Vec3::new(0.0, 1.0, 0.0),
                orientation: Quat::IDENTITY,
            }
            .relative_to(origin),
            vertices: vec![
                Vec3::new(-half, 0.0, -half),
                Vec3::new(half, 0.0, -half),
                Vec3::new(half, 0.0, half),
                Vec3::new(-half, 0.0, half),
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            kind: SurfaceKind::Table,
            last_changed: Duration::ZERO,
        });
        Ok(())
    }

    fn pulse(&mut self, source: InputId, intensity: f32, duration: Duration) -> Result<(), Error> {
        // Clamped, not refused: the core's word is a request, and a mock that rejected an out-of-range
        // intensity would be a mock that behaves unlike every platform. A NaN is the one value `clamp`
        // passes through, and every backend sends zero for it - so recording the NaN would be recording a
        // request no device ever receives.
        // An id past the set `inputs` hands out names no source at all, and every backend says so -
        // recording it would let a caller keep an id it never had.
        if source.get() >= INPUT_COUNT {
            return Err(Error::Unsupported("haptics on this source".into()));
        }
        let intensity = if intensity.is_nan() {
            0.0
        } else {
            intensity.clamp(0.0, 1.0)
        };
        self.pulses.push((source, intensity, duration));
        Ok(())
    }

    fn stop_pulse(&mut self, source: InputId) -> Result<(), Error> {
        // Same id rule as the other two, and the same answer for the same reason: a number past the set
        // `inputs` hands out names no source, and every backend says so rather than recording a stop nobody
        // felt.
        if source.get() >= INPUT_COUNT {
            return Err(Error::Unsupported("haptics on this source".into()));
        }
        self.stops.push(source);
        Ok(())
    }

    fn play_pcm(
        &mut self,
        source: InputId,
        samples: &[f32],
        sample_rate: f32,
    ) -> Result<(), Error> {
        if source.get() >= INPUT_COUNT {
            return Err(Error::Unsupported("haptics on this source".into()));
        }
        self.waveforms.push((source, samples.len(), sample_rate));
        Ok(())
    }

    fn end(&mut self, _frame: &mut Frame) -> Result<(), Error> {
        self.frame_open = false;
        Ok(())
    }
}
