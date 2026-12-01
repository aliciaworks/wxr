//! The provider's handles: the two null ones a create call writes into, and putting both back.
//!
//! A depth provider outlives every frame the session draws: it is made once at connect and destroyed once
//! when the session goes away, and the order of that destruction is the extension's, not this crate's. The
//! provider must be stopped first and must not be destroyed until its swapchain has been, so the two calls
//! that undo a session belong together, away from the code that reads a frame's measurement.
//!
//! The handles themselves are opaque, so the two null values here exist only because a create call takes an
//! out-parameter and the runtime writes the real handle into it. Nothing dereferences one before then.

use super::*;

/// A null depth provider, which is what the out-parameter of the create call begins as.
pub(super) fn null_provider() -> openxr_sys::EnvironmentDepthProviderMETA {
    // SAFETY: this is the null handle, and nothing dereferences it until the runtime has written one.
    unsafe { std::mem::zeroed() }
}

/// A null depth swapchain, which is what the out-parameter of the create call begins as.
pub(super) fn null_swapchain() -> openxr_sys::EnvironmentDepthSwapchainMETA {
    // SAFETY: this is the null handle, and nothing dereferences it until the runtime has written one.
    unsafe { std::mem::zeroed() }
}

/// Undo what had been made when a later step said no.
///
/// The same two calls in the order [`Drop for EnvironmentDepth`] gives them, with the stop left out because
/// nothing was started. `None` is the return before a swapchain existed.
pub(super) fn undo(
    table: &xr::raw::EnvironmentDepthMETA,
    provider: openxr_sys::EnvironmentDepthProviderMETA,
    swapchain: Option<openxr_sys::EnvironmentDepthSwapchainMETA>,
) {
    // SAFETY: both handles were made above, are being destroyed exactly once, and the swapchain goes before
    // the provider because the spec says a provider must not be destroyed until its swapchains are.
    unsafe {
        if let Some(swapchain) = swapchain {
            (table.destroy_environment_depth_swapchain)(swapchain);
        }
        (table.destroy_environment_depth_provider)(provider);
    }
}

impl Drop for EnvironmentDepth {
    fn drop(&mut self) {
        // The spec's order: a provider "must not be destroyed until all of its swapchains have been", and
        // stopping first too - a provider still producing into a swapchain that is about to go is the one
        // thing here that could race with the runtime rather than merely leak.
        //
        // A failure is nothing to do about: the handles are about to be dropped either way, so what is said
        // is only that it did not go smoothly.
        let (stopped, swapchain_gone, provider_gone) = unsafe {
            let stopped = if self.started {
                (self.table.stop_environment_depth_provider)(self.provider)
            } else {
                openxr_sys::Result::SUCCESS
            };
            let swapchain_gone = (self.table.destroy_environment_depth_swapchain)(self.swapchain);
            let provider_gone = (self.table.destroy_environment_depth_provider)(self.provider);
            (stopped, swapchain_gone, provider_gone)
        };
        if stopped != openxr_sys::Result::SUCCESS
            || swapchain_gone != openxr_sys::Result::SUCCESS
            || provider_gone != openxr_sys::Result::SUCCESS
        {
            log::debug!(
                "wxr-openxr: putting the depth provider back: {stopped:?}, \
                 {swapchain_gone:?}, {provider_gone:?}"
            );
        }
    }
}
