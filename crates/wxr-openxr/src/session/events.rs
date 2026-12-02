//! The session's own events, which are the runtime's news translated into the core's.
//!
//! Separate from the frame loop for the same reason the other backends separate theirs: polling is what a
//! frame loop does before it asks for a frame, and a state change or an input edge is not a thing the frame
//! itself contains. The frame loop's own answers live in `frames`.

use super::*;

impl OpenXrSession {
    /// OpenXR's own session state, which says more than the core's two axes do - the same thing
    /// [`wxr::Downcast::as_backend`] reaches, kept as a method because a program with an `OpenXrSession` should
    /// not have to go through `Any` to ask. It is written here, one rung at a time, as the runtime climbs.
    pub fn openxr_state(&self) -> xr::SessionState {
        self.openxr_state
    }

    /// A recenter whose time the frame clock has reached, if one is due.
    ///
    /// `predicted` is the display time of the last frame the app asked for - the clock every pose in this
    /// session is read against - so a change at or before it has happened to every pose the app can ask for
    /// next. The scan is over the queue rather than its front because two spaces can be changed at different
    /// times, and a later one that is due must not wait behind an earlier one that is not.
    fn due_reset(&mut self) -> Option<wxr::Event> {
        let now = self.predicted.as_nanos();
        let index = self
            .changes
            .iter()
            .position(|(at, _)| at.as_nanos() <= now)?;
        let (_, event) = self.changes.remove(index);
        Some(event)
    }

    pub(super) fn poll_impl(&mut self) -> Option<wxr::Event> {
        // A recenter whose moment has come, from an earlier poll: it is older news than anything the runtime
        // still has queued, and the frame clock is what says when it may be told.
        if let Some(event) = self.due_reset() {
            return Some(event);
        }

        // The press edges the last frame produced come first: they are this crate's own, and waiting for the
        // runtime to get round to an instance event to report them would be a delay with no cause.
        if let Some(hands) = self.hands.as_mut()
            && let Some(event) = hands.poll()
        {
            return Some(event);
        }

        // Making a raycaster is asynchronous and a future only moves when something polls it, so this is the
        // one place it does - and this is the call a frame loop makes every frame anyway, which is why the
        // future was chosen to be finished here rather than needing a call of its own.
        if let Some(raycast) = self.raycast.as_mut() {
            raycast.poll();
        }

        // Events come off the instance, one at a time. A state change is the one a frame loop acts on and a
        // profile change is the set of inputs changing under it; the rest are the runtime's business, and
        // skipping them is better than inventing a mapping for them.
        loop {
            match self.instance.poll_event(&mut self.events) {
                // Which controllers the runtime has bound, which is the set of inputs changing: what they then
                // *are* is the next frame's answer, from `inputs`.
                Ok(Some(xr::Event::InteractionProfileChanged(_))) => {
                    return Some(wxr::Event::InputsChanged);
                }
                Ok(Some(xr::Event::SessionStateChanged(event))) => {
                    let openxr = event.state();
                    self.openxr_state = openxr;
                    // OpenXR's ladder is where both of the core's axes are read from, and the interesting
                    // rung is `VISIBLE` without `FOCUSED`: a session on a display that nobody is attending
                    // to, which is exactly WebXR's `visible-blurred`.
                    // `STOPPING` is the runtime asking the app to end the session rather than the session
                    // already being over: the one thing `ExitRequested` is for, and the app is expected to
                    // shut down cleanly rather than have it done for it. The session is still here, so it is
                    // still `Ready` - just not on a display any more.
                    if openxr == xr::SessionState::STOPPING {
                        self.state = wxr::State::Ready;
                        self.visibility = wxr::Visibility::Hidden;
                        return Some(wxr::Event::ExitRequested);
                    }
                    let (state, visibility) = match openxr {
                        xr::SessionState::READY => {
                            // A session runs only after the app has begun it, and only once it is ready -
                            // the runtime says `XR_ERROR_SESSION_NOT_RUNNING` from `xrWaitFrame` until then,
                            // which is the one thing it will not do on the app's behalf. Beginning it is
                            // `begin_impl`'s business, on the frame that asks; polling only says what the
                            // runtime is waiting for.
                            (wxr::State::Ready, wxr::Visibility::Hidden)
                        }
                        xr::SessionState::IDLE | xr::SessionState::SYNCHRONIZED => {
                            (wxr::State::Ready, wxr::Visibility::Hidden)
                        }
                        xr::SessionState::VISIBLE => {
                            (wxr::State::Ready, wxr::Visibility::VisibleBlurred)
                        }
                        xr::SessionState::FOCUSED => (wxr::State::Ready, wxr::Visibility::Visible),
                        xr::SessionState::LOSS_PENDING | xr::SessionState::EXITING => {
                            (wxr::State::Ended, wxr::Visibility::Hidden)
                        }
                        // A state this crate has not learned is not a state to guess at: the session is
                        // still whatever it was, and the next event will say what happened.
                        _ => continue,
                    };
                    if state != self.state {
                        self.state = state;
                        return Some(wxr::Event::StateChanged(state));
                    }
                    if visibility != self.visibility {
                        self.visibility = visibility;
                        return Some(wxr::Event::VisibilityChanged(visibility));
                    }
                    continue;
                }
                // An anchor the runtime has finished making, which is not a core event: `wxr::Event` has no
                // way to say "the anchor you asked for exists now", because the core's shape for that is the
                // `None` `anchor_pose` already answers until it does. This is the backend noticing, and the
                // loop carries on rather than returning - there is nothing for the caller to do about it.
                Ok(Some(xr::Event::SpatialAnchorCreateCompleteFB(event))) => {
                    if let Some(anchors) = self.anchors.as_mut() {
                        anchors.complete(
                            event.request_id(),
                            event.result(),
                            event.space(),
                            event.uuid(),
                        );
                    }
                    continue;
                }
                // The storage side of an anchor: the component change that makes one storable, the save that
                // then keeps it, and the erase that forgets a name. None of these is a core event, for the
                // same reason creation is not - the answer shows up where the question was asked, in
                // `anchor_id` and `anchor_pose`.
                Ok(Some(xr::Event::SpaceSetStatusCompleteFB(event))) => {
                    if let Some(anchors) = self.anchors.as_mut() {
                        anchors.complete_status(
                            event.request_id(),
                            event.result(),
                            event.component_type(),
                            event.enabled(),
                        );
                    }
                    continue;
                }
                Ok(Some(xr::Event::SpacesSaveResultMETA(event))) => {
                    if let Some(anchors) = self.anchors.as_mut() {
                        anchors.complete_save(event.request_id(), event.result());
                    }
                    continue;
                }
                Ok(Some(xr::Event::SpacesEraseResultMETA(event))) => {
                    if let Some(anchors) = self.anchors.as_mut() {
                        anchors.complete_erase(event.request_id(), event.result());
                    }
                    continue;
                }
                // A lookup finishing, which is the one of the four that turns into a space.
                Ok(Some(xr::Event::SpaceDiscoveryCompleteMETA(event))) => {
                    if let Some(anchors) = self.anchors.as_mut() {
                        anchors.complete_discovery(event.request_id(), event.result());
                    }
                    continue;
                }
                // The display changing its own rate, which is news the app has no other way to hear. The new
                // rate is the answer; a value that is not a number of hertz is not one, so there is nothing
                // to report.
                Ok(Some(xr::Event::DisplayRefreshRateChangedFB(changed))) => {
                    let rate = changed.to_display_refresh_rate();
                    if rate.is_finite() {
                        return Some(wxr::Event::RefreshRateChanged(rate));
                    }
                    log::debug!(
                        "wxr-openxr: the display reported a refresh rate of {rate}, which is not one"
                    );
                    continue;
                }
                // The part of a view the display shows moving, which is news a renderer hears and then asks
                // about. The cached mask is dropped so the next ask reads the new one; an event for the other
                // view configuration names no view this backend draws, so there is nothing to say.
                Ok(Some(xr::Event::VisibilityMaskChangedKHR(changed))) => {
                    if changed.view_configuration_type()
                        == xr::ViewConfigurationType::PRIMARY_STEREO
                    {
                        let view = changed.view_index() as usize;
                        if let Some(visibility) = self.visibility_masks.as_mut() {
                            visibility.invalidate(view);
                            return Some(wxr::Event::VisibilityMaskChanged(view));
                        }
                    }
                    continue;
                }
                // A recenter the runtime is announcing. It names the reference space *type* and the time the
                // origin moves; the core's event names a handle and is the after-the-fact news WebXR sends, so
                // every space of that type is queued with the time and `due_reset` hands them over once the
                // frame clock has reached it. A type this session made no space of is another session's
                // change, or a space the app never asked for, and there is nothing here for it to move.
                Ok(Some(xr::Event::ReferenceSpaceChangePending(pending))) => {
                    let at = pending.change_time();
                    // `poseValid` is the runtime saying whether it knows how far the origin moved. A pose it
                    // does not stand behind is `None` rather than a zero pose a caller would apply as no
                    // movement - and the event is still news without it.
                    let transform = pending
                        .pose_valid()
                        .then(|| pose(pending.pose_in_previous_space()));
                    self.changes.extend(
                        resets_for(&self.kinds, pending.reference_space_type())
                            .map(|space| (at, wxr::Event::Reset { space, transform })),
                    );
                    // One whose time has already come is news now rather than at the next poll.
                    if let Some(event) = self.due_reset() {
                        return Some(event);
                    }
                    continue;
                }
                // Whether anyone is wearing the headset, which is not a core event: the core's
                // `Visibility` is whether the session is on a display, and a headset on a desk is running,
                // visible and empty. The runtime queues this when a session starts running as well as when
                // the answer changes, so the first poll of a begun session has it.
                Ok(Some(xr::Event::UserPresenceChangedEXT(changed))) => {
                    self.user_presence = Some(if changed.is_user_present() {
                        UserPresence::Present
                    } else {
                        UserPresence::Absent
                    });
                    continue;
                }
                Ok(Some(_)) => continue,
                Ok(None) => {
                    // A session the runtime has taken away is `Lost` once, after the state that said so: a frame
                    // loop that keeps polling is told the difference between over and gone.
                    if self.state == wxr::State::Ended && !self.lost {
                        self.lost = true;
                        return Some(wxr::Event::Lost);
                    }
                    return None;
                }
                Err(error) => {
                    log::error!("wxr-openxr: polling events: {error:?}");
                    // A poll that fails is the instance going away, which is the same ending a state event
                    // would have said. Say the state first if it has not been said, then `Lost` once: a
                    // persistent error must not turn every later poll into another `Lost`, and a caller that
                    // only ever hears `Lost` never sees the state that explains it.
                    if self.state != wxr::State::Ended {
                        self.state = wxr::State::Ended;
                        return Some(wxr::Event::StateChanged(wxr::State::Ended));
                    }
                    if !self.lost {
                        self.lost = true;
                        return Some(wxr::Event::Lost);
                    }
                    return None;
                }
            }
        }
    }
}
