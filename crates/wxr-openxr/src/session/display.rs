//! The display's own knobs: how fast it runs, and how much of each frame it can fill.
//!
//! Both are requests rather than promises - a runtime that cannot do either keeps what it has - and both
//! are vendor extensions whose concepts the core carries as capability bits.

use super::*;

impl OpenXrSession {
    pub(super) fn set_foveation_impl(&mut self, amount: f32) {
        // NaN is not a level and `clamp` passes it through: the match below would then fall to `HIGH` and ask
        // for the most foveation a runtime has in answer to a request that is not a number at all. Leave the
        // knob alone instead, which is what this does for a runtime without the extension too. An infinity is
        // out of range rather than outside the type, and the clamp below is the specification's answer to it.
        if amount.is_nan() {
            log::debug!("wxr-openxr: no foveation for {amount}, which is not a number");
            return;
        }
        // `XR_FB_foveation` has four levels rather than a fraction, so an amount becomes the nearest of them.
        // A runtime that does not list the extension is a runtime that does not foveate, and a profile is
        // where that is found out - which is a knob left alone rather than a frame to fail.
        let level = match amount.clamp(0.0, 1.0) {
            a if a <= 0.0 => xr::FoveationLevelFB::NONE,
            a if a < 0.34 => xr::FoveationLevelFB::LOW,
            a if a < 0.67 => xr::FoveationLevelFB::MEDIUM,
            _ => xr::FoveationLevelFB::HIGH,
        };
        let profile = match self
            .session
            .create_foveation_profile(Some(xr::FoveationLevelProfile {
                level,
                vertical_offset: 0.0,
                dynamic: xr::FoveationDynamicFB::DISABLED,
            })) {
            Ok(profile) => profile,
            Err(error) => {
                log::debug!("wxr-openxr: no foveation for {amount}: {error:?}");
                return;
            }
        };

        // The typed crate makes a profile and has no way to put one on a swapchain, so this is the one raw call
        // in this backend: `xrUpdateSwapchainFB` from `XR_FB_swapchain_update_state`, which is what a profile is
        // for.
        let Some(update) = self.instance.exts().fb_swapchain_update_state.as_ref() else {
            return;
        };
        // The typed crate makes a profile and keeps the swapchain state that carries it private, so this is the
        // one raw structure in this backend. Zeroed is the whole of what it starts as: empty flags, no chain.
        // SAFETY: this is a plain C structure - integers, an enum and two handles - so every bit pattern its
        // fields can hold is a valid one, which is the condition `zeroed` needs and the reason it is not UB
        // here. The fields are filled in below before the structure is handed to anything.
        let mut state: openxr_sys::SwapchainStateFoveationFB = unsafe { std::mem::zeroed() };
        state.ty = openxr_sys::StructureType::SWAPCHAIN_STATE_FOVEATION_FB;
        state.profile = profile.as_raw();
        // SAFETY: the swapchain is live for as long as this session is, and `state` and `profile` outlive the
        // call - the profile by being kept below, which is what `foveation` is for.
        let result = unsafe {
            (update.update_swapchain)(self.swapchain.as_raw(), &state as *const _ as *const _)
        };
        if result != openxr_sys::Result::SUCCESS {
            log::debug!("wxr-openxr: the swapchain would not take foveation {amount}: {result:?}");
            return;
        }
        self.foveation = Some(profile);
    }
}

impl OpenXrSession {
    pub(super) fn refresh_rates_impl(&mut self, out: &mut Vec<f32>) {
        if !self.refresh_rate {
            return;
        }
        match self.session.enumerate_display_refresh_rates() {
            Ok(rates) => out.extend(rates),
            Err(error) => log::debug!("wxr-openxr: asking for the refresh rates: {error:?}"),
        }
    }
}

impl OpenXrSession {
    pub(super) fn refresh_rate_impl(&mut self) -> Option<f32> {
        if !self.refresh_rate {
            return None;
        }
        // The rate in effect, not the one last requested: a runtime is free to keep its own until it can
        // change, which is what `xrRequestDisplayRefreshRateFB` is allowed to do.
        match self.session.get_display_refresh_rate() {
            Ok(rate) => Some(rate),
            Err(error) => {
                log::debug!("wxr-openxr: asking for the current refresh rate: {error:?}");
                None
            }
        }
    }
}

impl OpenXrSession {
    pub(super) fn set_refresh_rate_impl(&mut self, rate: f32) {
        if !self.refresh_rate {
            return;
        }
        if let Err(error) = self.session.request_display_refresh_rate(rate) {
            log::debug!("wxr-openxr: asking for {rate} Hz: {error:?}");
        }
    }
}

impl OpenXrSession {
    /// What this instance was made with, as the capability bits the core carries.
    ///
    /// Every bit is an extension that was actually enabled at `xrCreateInstance` or a facility that exists
    /// without one - a bit set for something not enabled would be a promise the session cannot keep, and the
    /// refusals in `layer` and the haptic calls are what an app gets if it asks anyway.
    pub(super) fn features_impl(&self) -> wxr::Features {
        // A quad layer is in the core specification rather than behind an extension, and a swapchain is the
        // only thing one needs - so every session of this backend has a quad, which is the one shape it makes.
        let mut features = wxr::Features::LAYER_QUAD;
        if self.refresh_rate {
            features = features.union(wxr::Features::REFRESH_RATE);
        }
        // One bit per composition-layer extension the instance was made with.
        for (enabled, bit) in [
            (self.layers_enabled.cylinder, wxr::Features::LAYER_CYLINDER),
            (self.layers_enabled.equirect, wxr::Features::LAYER_EQUIRECT),
            (self.layers_enabled.cube, wxr::Features::LAYER_CUBE),
        ] {
            if enabled {
                features = features.union(bit);
            }
        }
        // A hand tracker is the skeleton, so a session that was given one has hand tracking.
        if let Some(hands) = &self.hands
            && hands.has_tracking()
        {
            features = features.union(wxr::Features::HAND_TRACKING);
        }
        // The four ways a runtime can say what the room is, each set from whether the session actually has
        // one rather than from a flag the instance was made with. The difference matters for depth, which is
        // built eagerly and *started* at the first query: a runtime whose provider could not be made has no
        // measurement to offer, and one whose could has one the moment it is asked for.
        for (have, bit) in [
            (self.planes.is_some(), wxr::Features::PLANES),
            (self.anchors.is_some(), wxr::Features::ANCHORS),
            (self.raycast.is_some(), wxr::Features::HIT_TEST),
            (self.depth.is_some(), wxr::Features::DEPTH),
        ] {
            if have {
                features = features.union(bit);
            }
        }
        // Haptics: whether the session can be asked to buzz at all. A runtime without the extension cannot,
        // and one with it can - but which of its hands has an output path is a fact about each hand, and it
        // is `InputSource::haptics` that answers it rather than this session-wide bit. PCM is the waveform
        // on top of that vibration, a separate extension and so a separate bit.
        if self.haptics.feedback {
            features = features.union(wxr::Features::HAPTICS);
        }
        if self.haptics.pcm {
            features = features.union(wxr::Features::HAPTIC_PCM);
        }
        // Quad views are a configuration the runtime lists rather than a shape the app chooses, so the bit
        // is what says `quad_views` will answer instead of refusing.
        if self.quad_views {
            features = features.union(wxr::Features::QUAD_VIEWS);
        }
        // The foveating runtime is a system property turned into a cache at creation, so the bit is set
        // from the cache: a session answers `foveated_rendering` only where the runtime has the extension.
        if self.foveated_rendering {
            features = features.union(wxr::Features::FOVEATED_RENDERING);
        }
        // Whether the display can say which part of a view it shows, which is a fact about the instance that
        // was turned into a cache at session creation rather than asked now.
        if self.visibility_masks.is_some() {
            features = features.union(wxr::Features::VISIBILITY_MASK);
        }
        features
    }
}

/// Whether the system foveates on its own, from `XrSystemFoveatedRenderingPropertiesVARJO` chained to
/// `xrGetSystemProperties` - the one fact `XR_VARJO_foveated_rendering` states at the system level.
///
/// `false` when the instance was not made with the extension, would not answer, or answered no - the three
/// cases where there is no foveating runtime to ask. What the query cannot say is whether the runtime is
/// applying it *right now*: that is per-frame state in the configuration and locate chains, and a follow-up
/// this does not guess at.
pub(crate) fn foveated_rendering_supported(instance: &xr::Instance, system: xr::SystemId) -> bool {
    // A runtime that does not know the structure would reject the chain rather than ignore it, so it is
    // asked only where the extension was enabled.
    if instance.exts().varjo_foveated_rendering.is_none() {
        return false;
    }
    let mut properties =
        openxr_sys::SystemFoveatedRenderingPropertiesVARJO::out(std::ptr::null_mut());
    let mut system_properties = openxr_sys::SystemProperties::out(properties.as_mut_ptr().cast());
    // SAFETY: both structures are live out-parameters with their headers filled in, and the instance and
    // system are the runtime's own and outlive the call.
    let result = unsafe {
        (instance.fp().get_system_properties)(
            instance.as_raw(),
            system,
            system_properties.as_mut_ptr(),
        )
    };
    if result != openxr_sys::Result::SUCCESS {
        log::debug!("wxr-openxr: no foveated rendering support: {result:?}");
        return false;
    }
    // SAFETY: success is the runtime's promise that it filled in every structure in the chain it was given.
    let properties = unsafe { properties.assume_init() };
    properties.supports_foveated_rendering.into()
}
