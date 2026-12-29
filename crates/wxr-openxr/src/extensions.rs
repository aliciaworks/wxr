//! What this backend asks the runtime for, and why each one - the `ExtensionSet` that makes the instance.
//!
//! Every line follows the same rule: an extension is asked for only from a runtime that lists it.
//! `xrCreateInstance` refuses a request the runtime does not have, and a session that cannot be created at all
//! is worse than one without the feature - so this backend still loads on a runtime without
//! `XR_FB_color_space`, and the method that needs it answers `Unsupported`.
//!
//! The pairs are decided together. `XR_EXT_thermal_query` is asked for only where
//! `XR_EXT_performance_settings` is, because a temperature trend is a reading of the policy that extension
//! sets. Meta's persistence and discovery both build on `XR_FB_spatial_entity`, which is why each is gated on
//! it. And `XR_META_environment_raycast` is the pair the specification enforces with an error rather than a
//! silent no-op: without `XR_EXT_future` enabled alongside it, `xrCreateInstance` refuses with
//! `XR_ERROR_EXTENSION_DEPENDENCY_NOT_ENABLED`.
//!
//! `XR_EXT_haptic_feedback` is the exception the crate's own `ExtensionSet` leaves out: it knows the calls,
//! but the set has no field naming the extension, so it is asked for by name through the set's catch-all -
//! which is why the answer comes back beside the set rather than inside it.

use openxr as xr;

/// The set `xrCreateInstance` is given, beside the one extension that is not a field of it.
#[derive(Debug)]
pub(crate) struct Requested {
    /// The instance's extensions, chosen from what the runtime listed.
    pub extensions: xr::ExtensionSet,
    /// Whether `XR_EXT_haptic_feedback` was asked for by name. It is the one extension this crate requests
    /// that the set cannot name, and the answer is needed again when the session's haptics are decided.
    pub haptic_feedback: bool,
}

/// Which extensions this backend asks for, given the ones the runtime listed.
///
/// Taking the runtime's answer rather than reading it here keeps the decision in one place: `load` asks the
/// question once, and every request below is a field of the same answer.
pub(crate) fn requested(supported: &xr::ExtensionSet) -> Requested {
    let mut extensions = xr::ExtensionSet::default();
    // The *legacy* binding, and only it, because it is the one that takes an instance and a device that
    // already exist. Asking for both is not harmless: the crate prefers `XR_KHR_vulkan_enable2` when it
    // is there, and that is the path where the runtime makes the instance itself - the trap this backend
    // is written against. It is also the path where a runtime wants a `vkGetInstanceProcAddr` the app
    // never handed it, and says so: Monado refuses with
    // `xrGetVulkanGraphicsDeviceKHR(sys->vk_get_instance_proc_addr == NULL)`.
    extensions.khr_vulkan_enable = true;
    extensions.ext_local_floor = supported.ext_local_floor;
    // Whether anyone is wearing the device - an event and a system property, and the one answer the core's
    // `visibility` does not hold: a headset on a desk is visible and empty.
    extensions.ext_user_presence = supported.ext_user_presence;
    // Hand tracking is asked for the same way: a session with no skeleton is a session, and an instance the
    // runtime refuses is not.
    extensions.ext_hand_tracking = supported.ext_hand_tracking;
    // A hand's aim is a structure chained into the joint locations above, so it is only ever enabled beside
    // hand tracking: a runtime that lists it without the tracker has nowhere to write it, and the pair is
    // asked for together. A runtime without it is a hand with joints and no aim, which the method reports.
    extensions.fb_hand_tracking_aim = supported.fb_hand_tracking_aim && supported.ext_hand_tracking;
    // The two hand-interaction profiles, which are a second story about hands: tracking is where the
    // fingers are, and these are how a pinch and a grasp become a button. Each profile belongs to its own
    // extension and is only a path the runtime knows while that extension is enabled, so the two are
    // asked for separately and remembered for the profile table.
    extensions.ext_hand_interaction = supported.ext_hand_interaction;
    extensions.msft_hand_interaction = supported.msft_hand_interaction;
    // Quad views - the four-view foveated configuration - are asked for the same way every other
    // extension is: only where the runtime lists them. A runtime without them leaves `quad_views`
    // answering `Unsupported`, which is the answer a session without the feature gives everywhere.
    extensions.varjo_quad_views = supported.varjo_quad_views;
    // The five controllers whose profile comes from an extension of its own. Same rule again - each only
    // from a runtime that lists it - and the table below is what reads the answer.
    extensions.ext_samsung_odyssey_controller = supported.ext_samsung_odyssey_controller;
    extensions.ext_hp_mixed_reality_controller = supported.ext_hp_mixed_reality_controller;
    extensions.htc_vive_cosmos_controller_interaction =
        supported.htc_vive_cosmos_controller_interaction;
    extensions.meta_touch_controller_plus = supported.meta_touch_controller_plus;
    extensions.fb_touch_controller_pro = supported.fb_touch_controller_pro;
    // The eyes' pose, which is a profile of its own rather than a hand - and the same rule once more.
    extensions.ext_eye_gaze_interaction = supported.ext_eye_gaze_interaction;
    // The eyes again, one eye at a time: `XR_FB_eye_tracking_social` is per-eye poses where the extension
    // above is one ray. Asked for the same way - only from a runtime that lists it - and a runtime without
    // it is a session with a gaze source and no per-eye answers.
    extensions.fb_eye_tracking_social = supported.fb_eye_tracking_social;
    // Foveation is two extensions that go together: one makes a profile, the other puts it on the swapchain
    // the compositor samples. Both only from a runtime that lists them, like the two above.
    extensions.fb_foveation = supported.fb_foveation;
    extensions.fb_swapchain_update_state = supported.fb_swapchain_update_state;
    // And the foveation the runtime does on its own: gaze-driven, per its own settings, with the app's
    // `set_foveation` not in the loop. Same rule - only from a runtime that lists it - and the system
    // property below is what a session reads to answer whether the runtime has it.
    extensions.varjo_foveated_rendering = supported.varjo_foveated_rendering;

    // The three composition-layer shapes beyond the core quad, asked for the same way: each only from a
    // runtime that lists it. What the instance was made with is what a session can hand over, so it is
    // remembered rather than asked again - `xrCreateInstance` is the one place the answer exists.
    extensions.khr_composition_layer_cylinder = supported.khr_composition_layer_cylinder;
    extensions.khr_composition_layer_equirect2 = supported.khr_composition_layer_equirect2;
    extensions.khr_composition_layer_cube = supported.khr_composition_layer_cube;
    // And the one that is not a shape: the app's own depth, which a compositor reprojects with. The same
    // rule again, and whether the session has a swapchain to give it is decided in
    // `session/depth_submission.rs`.
    extensions.khr_composition_layer_depth = supported.khr_composition_layer_depth;
    // How many pixels one of those layers wants to have, which is one call rather than a capability a
    // session runs without. Asked for like the rest - only from a runtime that lists it - and a runtime
    // without it is one whose layer sizes are the app's to choose, which is where every app starts.
    extensions.meta_recommended_layer_resolution = supported.meta_recommended_layer_resolution;
    // And the frame between two of ours: Meta's space warp, which needs the depth above as its pair. Only
    // from a runtime that lists it, like the rest.
    extensions.fb_space_warp = supported.fb_space_warp;
    // The display's rate: Meta's extension, and asked for the same way - only from a runtime that lists
    // it. A runtime without it is a runtime whose display runs at one rate, which is a fact and not a
    // failure.
    extensions.fb_display_refresh_rate = supported.fb_display_refresh_rate;
    // Which part of each eye's view the display shows. Asked for the same way - only from a runtime that
    // lists it - and a runtime without it draws every pixel it renders, which is a whole view and not a
    // failure.
    extensions.khr_visibility_mask = supported.khr_visibility_mask;
    // The shape a runtime ships for a device it can see: a controller's model and the keyboard's, which
    // is `XR_FB_render_model`. Asked for the same way - only from a runtime that lists it - and a runtime
    // without it has no model to give, which `render_model` reports rather than a startup that fails.
    extensions.fb_render_model = supported.fb_render_model;
    // Where the keyboard a person is typing on actually is. The render model above can draw one, but only
    // this extension says which keyboard it is and where it sits - so it is asked for the same way, only
    // from a runtime that lists it, and a runtime without it is a session whose keyboard is the app's guess.
    extensions.fb_keyboard_tracking = supported.fb_keyboard_tracking;
    // What the hardware can be asked to do, and how close it is to throttling. Both halves are asked for
    // the same way - only from a runtime that lists them - and a runtime with neither is one whose
    // hardware the app cannot ask about, which the two calls report rather than a startup that fails.
    extensions.ext_performance_settings = supported.ext_performance_settings;
    extensions.ext_thermal_query =
        supported.ext_thermal_query && supported.ext_performance_settings;
    // The gamut a frame is in and the one the display itself was built for. One extension because the
    // two questions are the same conversation, asked for the same way - only from a runtime that lists
    // it - and a runtime without it leaves the gamut to the compositor, which is a fact and not a
    // failure.
    extensions.fb_color_space = supported.fb_color_space;
    // The runtime's own counters: how long a frame took on the CPU and the GPU, how busy each was, what the
    // clocks were doing. Asked for the same way - only from a runtime that lists it - and a runtime without
    // it is one whose frame cost the app has to measure itself, which the four calls report rather than a
    // startup that fails.
    extensions.meta_performance_metrics = supported.meta_performance_metrics;
    // Multimodal input: the hands and the controllers tracked at once, which the runtime starts paused. Asked
    // for the same way - only from a runtime that lists it - and a runtime without it tracks one or the other,
    // which `set_simultaneous_tracking` reports rather than a startup that fails.
    extensions.meta_simultaneous_hands_and_controllers =
        supported.meta_simultaneous_hands_and_controllers;
    // The runtime's own complaints: a diagnostic rather than a capability, asked for the same way and for the
    // reason `crate::debug` gives - a runtime without it logs to a file nobody opened.
    extensions.ext_debug_utils = supported.ext_debug_utils;

    // The four ways a runtime can say what the room is: the surfaces it has found, the places it is
    // keeping fixed, where a ray meets things, and how far away the walls are. Asked for the same way as
    // every extension above - only from a runtime that lists it - and an instance the runtime refuses is
    // worse than a session without a floor.
    //
    // One of them is two, in a way the name does not show: `XR_META_environment_raycast` requires
    // `XR_EXT_future` to be enabled alongside it or `xrCreateInstance` refuses the pair outright with
    // `XR_ERROR_EXTENSION_DEPENDENCY_NOT_ENABLED`. So they are decided together, and a runtime missing
    // the future is a runtime without a raycaster too - which is what `spatial` below will say.
    extensions.ext_plane_detection = supported.ext_plane_detection;
    extensions.fb_spatial_entity = supported.fb_spatial_entity;
    // The pair that keeps an anchor's name between runs: Meta's persistence for the save and erase, and
    // its discovery for finding a saved place again. Both, because a name that can be written and not
    // read back is not one - `SpatialExtensions::persistence` is where the pair is decided and
    // `session/persistence.rs` is what uses it. Both also depend on `XR_FB_spatial_entity`, which is why
    // they are gated on it: a runtime that lists one without the other would otherwise get an instance
    // that `xrCreateInstance` refuses for a missing dependency.
    extensions.meta_spatial_entity_persistence =
        supported.meta_spatial_entity_persistence && supported.fb_spatial_entity;
    extensions.meta_spatial_entity_discovery =
        supported.meta_spatial_entity_discovery && supported.fb_spatial_entity;
    extensions.meta_environment_depth = supported.meta_environment_depth;
    extensions.meta_environment_raycast =
        supported.meta_environment_raycast && supported.ext_future;
    extensions.ext_future = extensions.meta_environment_raycast;
    // Haptics. `XR_EXT_haptic_feedback` is the one that matters, and it is the one extension the crate
    // leaves out of its `ExtensionSet`: it knows the calls - `xrApplyHapticFeedback` is loaded with the
    // instance like every other entry point - but the set has no field naming it, so it is asked for by
    // name through the set's catch-all, and only from a runtime that lists it. Meta's waveform builds on
    // top of it, so it is asked for only where both are there.
    let feedback = supported
        .other
        .iter()
        .any(|name| name.as_slice() == b"XR_EXT_haptic_feedback".as_slice());
    if feedback {
        extensions.other.push(b"XR_EXT_haptic_feedback".to_vec());
    }
    extensions.fb_haptic_pcm = feedback && supported.fb_haptic_pcm;

    Requested {
        extensions,
        haptic_feedback: feedback,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A capability the runtime lists is asked for. The debug-utils and simultaneous-tracking lines once
    /// shared one comment, and the second assignment was lost in it - a session that asked for neither can
    /// never turn either on, and nothing about the code that uses them would say so.
    #[test]
    fn a_capability_the_runtime_lists_is_requested() {
        let mut supported = xr::ExtensionSet::default();
        supported.meta_simultaneous_hands_and_controllers = true;
        supported.ext_debug_utils = true;
        supported.fb_eye_tracking_social = true;
        supported.ext_user_presence = true;
        supported.meta_recommended_layer_resolution = true;
        supported.fb_keyboard_tracking = true;
        supported.ext_hand_tracking = true;
        supported.fb_hand_tracking_aim = true;
        let requested = requested(&supported);
        assert!(requested.extensions.meta_simultaneous_hands_and_controllers);
        assert!(requested.extensions.ext_debug_utils);
        assert!(requested.extensions.fb_eye_tracking_social);
        assert!(requested.extensions.ext_user_presence);
        assert!(requested.extensions.meta_recommended_layer_resolution);
        assert!(requested.extensions.fb_keyboard_tracking);
        assert!(requested.extensions.fb_hand_tracking_aim);
    }

    /// `XR_FB_haptic_pcm` is Meta's waveform on top of `XR_EXT_haptic_feedback`, and asking for it without
    /// the base extension is asking for a dependency the runtime will refuse. The pair is decided in one
    /// place, so the test is that the second bit follows the first.
    #[test]
    fn haptic_pcm_is_requested_only_with_the_vibration_extension() {
        let mut supported = xr::ExtensionSet::default();
        supported.fb_haptic_pcm = true;
        let without = requested(&supported);
        assert!(!without.haptic_feedback);
        assert!(!without.extensions.fb_haptic_pcm);

        supported.other.push(b"XR_EXT_haptic_feedback".to_vec());
        let with = requested(&supported);
        assert!(with.haptic_feedback);
        assert!(with.extensions.fb_haptic_pcm);
    }
}
