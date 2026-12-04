//! The frame lifecycle: taking the compositor's frame, reading the views off it, and handing it back.
//!
//! Separate from `dispatch` for the same reason `sources` is, and it is the more complete case: the
//! `wxr::Session` implementation is one block of *answers*, and this is the part of it that is a sequence -
//! a frame is asked for, its drawables are chosen, its views are read inside a window the compositor opens,
//! and it is submitted. `dispatch` is read for what this session says; this is read for what it does, in
//! what order, and which of those steps the compositor is holding a door open for.
//!
//! **The ordering is the content.** `predict_timing` before the drawable is queried, the drawable read
//! inside the update window, `end_update` in the branch that renders and *not* in the one where the frame
//! was cancelled. None of that is this backend's policy - it is what the `CompositorServices` headers say
//! happens to a client that does otherwise, and a frame that is submitted out of order is a frame the
//! compositor aborts on rather than one it draws badly.

use super::*;

/// One eye as the drawable describes it: the eye's place in device space, its projection, and the part of
/// the frame's images it draws into.
///
/// Cached because the compositor's update window closes on the first `views`, and reading the drawable after
/// that is the access its header forbids. A caller that asks for the same frame's views again - in another
/// space, or because it retried - gets this frame's eyes with the new head, not a second trip to the drawable.
pub(super) struct EyeView {
    device_from_eye: Mat4,
    projection: Mat4,
    image: usize,
    layer: u32,
    viewport: wxr::Viewport,
}

impl AppleSession {
    pub(super) fn begin_impl(
        &mut self,
        _now: Duration,
        out: &mut wxr::Frame,
    ) -> Result<(), wxr::Error> {
        self.release();
        out.reset();
        // The deadline, the input time, the two frame numbers and the capture promise belong to this frame
        // rather than to its head, so they are cleared here and not in `reset` - `views` starts with `reset`,
        // and a frame's eyes are not its clock or its protection.
        out.rendering_deadline = None;
        out.optimal_input_time = None;
        out.index = None;
        out.presentation_index = None;
        out.content_capture_protected = None;
        // An invalidated layer hands out no more frames, and waiting for one is a frame loop that never stops.
        // The state is already `Ended`, so this is the answer the core has for it rather than a second guess.
        if self.layer_state().0 == wxr::State::Ended {
            out.state = wxr::FrameState::Exit;
            return Ok(());
        }
        out.state = wxr::FrameState::Wait;

        // The layer has a frame when it has one, and `nil` when it does not: paused, or a frame already in
        // flight. Waiting is the right answer to both, and neither of them is an error.
        // SAFETY: the layer renderer is live, and a frame it returns is used until `end` gives it back.
        self.frame = unsafe { cp_layer_renderer_query_next_frame(&self.renderer) };
        if self.frame.is_null() {
            return Ok(());
        }

        // The compositor's order matters here: `cp_frame_predict_timing` must be called before the frame's
        // drawable is queried - the header says so - and a frame asked the other way round is a client bug the
        // compositor aborts on. The timing is what every pose in the frame is predicted for.
        //
        // SAFETY: the frame is the layer's, it is not in flight twice, and it is read between this
        // `start_update` and the `end_update` that `views` performs.
        let (deadline, optimal_input) = unsafe {
            cp_frame::start_update(self.frame);
            let timing = cp_frame::predict_timing(self.frame);
            // `now` is not used: the compositor's clock is a Mach one and comparing it against a wall clock
            // is a comparison between two unrelated epochs. What it predicts is what is wanted anyway.
            let seconds =
                cp_time::to_cf_time_interval(cp_frame_timing::presentation_time(timing)).max(0.0);
            self.predicted = Duration::from_secs_f64(seconds);
            // The two ends of the budget the frame is drawn in: when the input should be read and when every
            // bit of work must be finished. Both come from the same call as the presentation time and are on
            // the same clock, which is what makes them comparable with it.
            let deadline = Duration::from_secs_f64(
                cp_time::to_cf_time_interval(cp_frame_timing::rendering_deadline(timing)).max(0.0),
            );
            let optimal_input = Duration::from_secs_f64(
                cp_time::to_cf_time_interval(cp_frame_timing::optimal_input_time(timing)).max(0.0),
            );
            // And the time this frame's ARKit anchors are asked about, which is not the presentation one: the
            // compositor's header names `trackable_anchor_time` for predicting a trackable anchor, and says
            // the offset between the two is variable, so it is read per frame rather than derived.
            self.anchor_time = Some(cp_time::to_cf_time_interval(
                cp_frame_timing::trackable_anchor_time(timing),
            ));

            // Where the head will be when this is shown, predicted for the presentation time. It is kept
            // because the drawable that is told about it does not exist yet - and so is whether ARKit
            // measured that place, which is the one fact about the head `CompositorServices` does not say.
            let device = self.arkit.as_ref().and_then(|arkit| arkit.device(seconds));
            self.origin = device.map(|device| device.transform);
            self.emulated = device.is_some_and(|device| device.emulated);
            (deadline, optimal_input)
        };

        // SAFETY: the frame is live, the timing above is already read, and the drawables are read before the
        // update window closes.
        let (queried, drawable) = unsafe {
            let array = cp_frame::query_drawables(self.frame);
            if array.is_null() {
                (0, std::ptr::null_mut())
            } else {
                // The array holds one drawable per display target - what the wearer sees, and a capture one
                // for streaming - and it is the built-in one that a person is looking at. It also has to be
                // one the compositor has let go: `cp_drawable_get_state` is the header's answer to whether a
                // drawable is ready for drawing, and one it still owns is a frame to wait another for rather
                // than memory to draw into.
                let count = cp_drawable_array::count(array);
                let found = (0..count)
                    .map(|index| cp_drawable_array::drawable(array, index))
                    .find(|drawable| {
                        !drawable.is_null()
                            && cp_drawable::target(*drawable) == cp_drawable_target::built_in
                            && cp_drawable::state(*drawable) == cp_drawable_state::rendering
                    })
                    .unwrap_or(std::ptr::null_mut());
                (count, found)
            }
        };
        self.drawable = drawable;
        // The two numbers the compositor keeps, and what it promises about capturing the picture. All three
        // are known as soon as the frame is, so `begin` is where they are read - the header only promises what
        // each counter numbers, not that they agree, and the capture promise is the drawable's own.
        // SAFETY: the frame is live, and a non-null drawable is this frame's until `end`.
        unsafe {
            out.index = Some(cp_frame::frame_index(self.frame));
            if !drawable.is_null() {
                out.presentation_index = Some(cp_drawable::presentation_frame_index(drawable));
                out.content_capture_protected =
                    Some(cp_drawable::is_content_capture_protected(drawable));
            }
        }
        if queried == 0 {
            // The header on `cp_frame_query_drawables` is exact about this case: an empty array means the
            // frame was cancelled, and it "should be discarded and is invalid to access" - which is what
            // makes the `end_update` in the branch below wrong here rather than merely unnecessary. The
            // update window opened above is left to the compositor: it cancelled the frame, so there is
            // nothing to close it on, and closing it is the access the header forbids. This is a cold
            // start's answer - the immersive space is still coming up and the layer hands out a frame it
            // will not serve - so the frame goes back untouched and the next one is asked for.
            self.release();
            return Ok(());
        }
        if self.drawable.is_null() {
            // A frame with no drawable ready is discarded - the array had none, or the built-in one is one the
            // compositor is still holding - but the update window it opened still has to close before the
            // frame is given back: `views` is not reached for a frame that is not rendered.
            // SAFETY: the frame is begun above and has not been given back.
            unsafe { cp_frame::end_update(self.frame) };
            self.release();
            return Ok(());
        }

        // SAFETY: the drawable is this frame's and is live until `end`.
        unsafe {
            // Where the head will be when this is shown, handed to the compositor, which compares it with
            // where the head actually is and reprojects the frame if the two disagree. Doing this is what
            // makes content hold still in the room instead of swimming behind every movement of the head.
            if let (Some(arkit), Some(_)) = (&self.arkit, self.origin) {
                sys::cp_drawable_set_device_anchor(self.drawable, arkit.anchor());
            }

            // Far first: a `CompositorServices` drawable wants reverse-Z, and its pair is read that way round
            // - see `sys::cp_drawable_set_depth_range`.
            if let Some(range) = self.depth_range {
                sys::cp_drawable_set_depth_range(
                    self.drawable,
                    sys::Float2([range.far, range.near]),
                );
            }
            // And what the drawable actually holds now, which is the app's pair when it has one and the layer
            // configuration's own until then. Read back rather than remembered, because only the drawable
            // knows the second case - and read after the set above, so the two agree when the app did say.
            let range = sys::cp_drawable_get_depth_range(self.drawable);
            self.depth_in_force = Some(depth_range(range.0));
            // One map per image, and none at all unless the layer was configured to foveate: the count is the
            // compositor's answer to "did you", which is why it is read rather than remembered.
            let mapped = cp_drawable::rasterization_rate_map_count(self.drawable);
            // Zero unless the layer was configured to write tracking areas, which is the compositor's own
            // answer to "did you" rather than a flag this crate remembers from a configuration it never saw.
            let tracking = cp_drawable::tracking_areas_texture_count(self.drawable);
            for index in 0..cp_drawable::texture_count(self.drawable) {
                self.textures.push(FrameImage {
                    color: cp_drawable::color_texture(self.drawable, index),
                    depth: cp_drawable::depth_texture(self.drawable, index),
                    rate_map: (index < mapped)
                        .then(|| cp_drawable::rasterization_rate_map(self.drawable, index)),
                    tracking_areas: (index < tracking)
                        .then(|| cp_drawable::tracking_areas_texture(self.drawable, index)),
                });
            }
        }

        out.predicted_display_time = self.predicted;
        out.rendering_deadline = Some(deadline);
        out.optimal_input_time = Some(optimal_input);
        out.state = wxr::FrameState::Render;
        Ok(())
    }

    pub(super) fn views_impl(
        &mut self,
        space: wxr::ReferenceSpace,
        out: &mut wxr::Frame,
    ) -> Result<(), wxr::Error> {
        // Asking twice replaces the eyes rather than adding a second pair to the same frame, and a call that
        // fails replaces the whole answer with nothing: a caller that logs a `NoSpace` and ends the frame must
        // not have the last call's eyes presented at a head pose from that call's space. `reset` also leaves
        // the speed at `None`, which is this backend's answer anyway: `CompositorServices` reports a device
        // transform per frame and no velocity.
        out.reset();
        if !self.has_space(space) {
            return Err(wxr::Error::NoSpace(space.kind));
        }
        if self.drawable.is_null() {
            return Ok(());
        }
        // The compositor's update window is open until the first `views` closes it, and the drawable may not
        // be read afterwards. Read its eyes once, keep them, and close the window here rather than on every
        // call - a second call uses the cache.
        if !self.updated {
            // SAFETY: the drawable is this frame's and is live until `end`. Every index below is below the
            // view count just read, and the texture map lives as long as the view it came from.
            self.eyes = unsafe {
                (0..cp_drawable::view_count(self.drawable))
                    .map(|index| {
                        let view = cp_drawable::view(self.drawable, index);
                        let map = cp_view::view_texture_map(view);
                        let viewport = cp_view_texture_map::viewport(map);
                        EyeView {
                            // `device from view`: the eye's own place in device space. It is a pose
                            // already, so nothing inverts it - the eye-in-space transform is `head * this`.
                            device_from_eye: Mat4::from_cols_array(
                                &sys::cp_view_get_transform(view).0,
                            ),
                            // A mixed-reality layer refuses `cp_view_get_tangents` and wants the projection
                            // matrix instead; the four openings are read back out of it for `fov` below.
                            projection: Mat4::from_cols_array(
                                &sys::cp_drawable_compute_projection(
                                    self.drawable,
                                    cp_axis_direction_convention::right_up_back,
                                    index,
                                )
                                .0,
                            ),
                            image: cp_view_texture_map::texture_index(map),
                            layer: cp_view_texture_map::slice_index(map) as u32,
                            viewport: wxr::Viewport {
                                x: viewport.originX.max(0.0) as u32,
                                y: viewport.originY.max(0.0) as u32,
                                width: viewport.width.max(0.0) as u32,
                                height: viewport.height.max(0.0) as u32,
                            },
                        }
                    })
                    .collect::<Vec<_>>()
            };
            // The queries are finished; rendering starts after this and the frame is submitted in `end`.
            // SAFETY: the frame is the one begun above and has not been given back.
            unsafe { cp_frame::end_update(self.frame) };
            self.updated = true;
        }

        // The head in the space, and then each eye around it: the compositor's eye transforms are already
        // relative to the wearer, so the viewer is the device and an eye is `head * device_from_eye`.
        let head = self.device_in_space(space);
        out.viewer = wxr_render::pose_from_transform(head);
        // Whether that place was measured, from the device anchor this frame's projection was predicted
        // against: ARKit's `tracked` says yes, and a direction with no measured place says no.
        out.emulated_position = self.emulated;
        let count = self.eyes.len();
        for (index, eye) in self.eyes.iter().enumerate() {
            out.views_mut().push(wxr::View {
                eye: if count == 1 {
                    wxr::Eye::Mono
                } else if index == 0 {
                    wxr::Eye::Left
                } else {
                    wxr::Eye::Right
                },
                pose: wxr_render::pose_from_transform(head * eye.device_from_eye),
                fov: wxr_render::angles(eye.projection),
                viewport: eye.viewport,
                image: eye.image,
                layer: eye.layer,
                // Every eye here is the wearer's: a CompositorServices layer has no spectator camera in
                // its view list, so there is nothing that could be one.
                is_first_person_observer: false,
                recommended_viewport_scale: None,
            });
        }
        Ok(())
    }

    pub(super) fn end_impl(&mut self, _frame: &mut wxr::Frame) -> Result<(), wxr::Error> {
        if self.frame.is_null() {
            return Ok(());
        }
        // A caller may end a frame without asking for its views - one that decided not to draw, or that
        // only wanted the timing `begin` predicted. The update window is still open then, and submission
        // has to follow its close rather than open it. `views` is the normal place this happens, because
        // the caller renders between the two; a frame with no views has nothing to render.
        // SAFETY: the frame is the one begun above and has not been given back.
        if !self.updated {
            unsafe { cp_frame::end_update(self.frame) };
            self.updated = true;
        }
        // SAFETY: the frame is the one begun above and has not been given back.
        unsafe {
            cp_frame::start_submission(self.frame);
            self.present();
            cp_frame::end_submission(self.frame);
        }
        self.release();
        Ok(())
    }
}

/// A drawable's depth pair as the core's, which is the other way round: `CompositorServices` puts the far
/// plane in `x` and the near one in `y`, so an index is not the field order a reader would guess.
fn depth_range(pair: [f32; 2]) -> wxr::DepthRange {
    wxr::DepthRange {
        near: pair[1],
        far: pair[0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Getting this round the wrong way is a projection whose near plane is a kilometre out, and a picture
    /// of one colour - which is why the pair is read through a function with a name rather than indexed.
    #[test]
    fn a_drawable_pair_is_read_far_first() {
        let range = depth_range([1000.0, 0.1]);
        assert_eq!(range.near, 0.1);
        assert_eq!(range.far, 1000.0);
    }
}
