//! What the hardware can be asked to do, and how close it is to throttling - `XR_EXT_performance_settings`
//! and `XR_EXT_thermal_query`.
//!
//! An XR frame has very little slack, and the same processor is drawing it and compositing it. These two
//! extensions are the conversation about that: the app says how hard it wants the CPU and GPU to work, and
//! the runtime answers with how much thermal headroom is left and which way the temperature is moving. Both
//! pieces of vocabulary are the backend's rather than the core's, because neither WebXR nor CompositorServices
//! has a word for them - a renderer on another platform has nothing to translate these into.
//!
//! The hints are hints: the runtime picks the clock, and a level is a request for a policy rather than a
//! setting it must honour. The thermal answer is a measurement, and the one that matters is `headroom` -
//! degrees Celsius between the most critical sensor in the domain and the temperature at which the runtime
//! starts to throttle. A negative slope is a domain cooling down.
//!
//! **What is not here:** the performance extension's notifications, `XrEventDataPerfSettingsEXT`. They are a
//! level change in one of three sub-domains, and the core's `Event` has no vocabulary for a sub-domain or a
//! thermal level; turning them into a core event would invent a shape the other backends cannot fill.
//! [`OpenXrSession::thermal_trend`] asks the same question on demand, which is enough for a renderer that
//! checks once a frame or once a second.

use super::*;

/// Which part of the system a hint or a measurement is about, `XrPerfSettingsDomainEXT`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PerformanceDomain {
    /// The processors doing the app's own work.
    Cpu,
    /// The processors drawing the frames.
    Gpu,
}

/// How hard the app is asking the runtime to push a domain, `XrPerfSettingsLevelEXT`.
///
/// The runtime's default is [`SustainedHigh`](Self::SustainedHigh), so asking for that is asking for what it
/// would have done anyway. The two ends are the interesting ones: power savings for a static screen the user
/// is reading, and boost for a scene that has to be right for a few seconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PerformanceLevel {
    /// A section that does not need a frame on time - a head-locked menu, or a loading screen.
    PowerSavings,
    /// A low and stable load, where saving power matters more than the occasional late frame.
    SustainedLow,
    /// The default: consistent frames, within what the device can sustain.
    SustainedHigh,
    /// Above what is thermally sustainable, for a short set piece - the extension says under thirty seconds.
    Boost,
}

/// How close a domain is to throttling, `XrPerfSettingsNotificationLevelEXT`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThermalLevel {
    /// No mitigation is needed beyond what is already happening.
    Normal,
    /// An early warning: start reducing work so the domain can return to [`Normal`](Self::Normal).
    Warning,
    /// The domain is already significantly degraded, and the app should act drastically.
    Impaired,
}

/// What `xrThermalGetTemperatureTrendEXT` measured of one domain.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ThermalTrend {
    /// The worst notification level in the domain, which is the one to act on.
    pub level: ThermalLevel,
    /// Degrees Celsius between the most critical temperature in the domain and its throttling threshold.
    pub headroom_celsius: f32,
    /// Degrees Celsius per second, positive while the domain is heating up.
    pub slope_celsius_per_second: f32,
}

impl OpenXrSession {
    /// Ask the runtime to aim a domain at a performance level, which is
    /// `xrPerfSettingsSetPerformanceLevelEXT`.
    ///
    /// The level is a policy, not a clock: the runtime decides what it can give, and a device that cannot
    /// boost is not an error. `Unsupported` when the instance was not made with
    /// `XR_EXT_performance_settings` - the one case where the request has nowhere to go.
    pub fn set_performance_level(
        &self,
        domain: PerformanceDomain,
        level: PerformanceLevel,
    ) -> Result<(), wxr::Error> {
        let table = self
            .instance
            .exts()
            .ext_performance_settings
            .as_ref()
            .ok_or_else(|| wxr::Error::Unsupported("performance settings".into()))?;
        // SAFETY: the session is live for the whole of this borrow, and the extension's table was loaded
        // for this instance, which is what says the runtime takes the call.
        let result = unsafe {
            (table.perf_settings_set_performance_level)(
                self.session.as_raw(),
                to_domain(domain),
                to_level(level),
            )
        };
        if result != openxr_sys::Result::SUCCESS {
            return Err(wxr::Error::Rejected(format!("{result:?}").into()));
        }
        Ok(())
    }

    /// Ask how close a domain is to throttling, which is `xrThermalGetTemperatureTrendEXT`.
    ///
    /// `Unsupported` when the instance was not made with `XR_EXT_thermal_query`. The answer is the
    /// runtime's current view of the hardware, so asking once a second is the usual shape; asking every frame
    /// is a call the runtime has to service for a number that changes slowly.
    pub fn thermal_trend(&self, domain: PerformanceDomain) -> Result<ThermalTrend, wxr::Error> {
        let table = self
            .instance
            .exts()
            .ext_thermal_query
            .as_ref()
            .ok_or_else(|| wxr::Error::Unsupported("thermal query".into()))?;
        // The out-parameters begin at the least alarming answers, so a runtime that wrote none of them still
        // returns something a caller can read - though the call's result is what says whether it did.
        let mut level = openxr_sys::PerfSettingsNotificationLevelEXT::NORMAL;
        let mut headroom = 0.0f32;
        let mut slope = 0.0f32;
        // SAFETY: the session is live, all three out-parameters are live and writable, and the table was
        // loaded for this instance.
        let result = unsafe {
            (table.thermal_get_temperature_trend)(
                self.session.as_raw(),
                to_domain(domain),
                &mut level,
                &mut headroom,
                &mut slope,
            )
        };
        if result != openxr_sys::Result::SUCCESS {
            return Err(wxr::Error::Rejected(format!("{result:?}").into()));
        }
        Ok(ThermalTrend {
            level: thermal_level(level),
            headroom_celsius: headroom,
            slope_celsius_per_second: slope,
        })
    }
}

/// The extension's domain for one of this backend's two.
fn to_domain(domain: PerformanceDomain) -> openxr_sys::PerfSettingsDomainEXT {
    match domain {
        PerformanceDomain::Cpu => openxr_sys::PerfSettingsDomainEXT::CPU,
        PerformanceDomain::Gpu => openxr_sys::PerfSettingsDomainEXT::GPU,
    }
}

/// The extension's level for one of the app's four.
fn to_level(level: PerformanceLevel) -> openxr_sys::PerfSettingsLevelEXT {
    match level {
        PerformanceLevel::PowerSavings => openxr_sys::PerfSettingsLevelEXT::POWER_SAVINGS,
        PerformanceLevel::SustainedLow => openxr_sys::PerfSettingsLevelEXT::SUSTAINED_LOW,
        PerformanceLevel::SustainedHigh => openxr_sys::PerfSettingsLevelEXT::SUSTAINED_HIGH,
        PerformanceLevel::Boost => openxr_sys::PerfSettingsLevelEXT::BOOST,
    }
}

/// The three levels the extension defines, with anything else treated as the quiet one.
///
/// The raw type is a newtype rather than an enum, so a runtime can put a number in it that this crate has
/// never heard of. That is not a reason to fail the query: the level is newer than the crate, and the two
/// numbers beside it are still the measurement the app asked for.
fn thermal_level(level: openxr_sys::PerfSettingsNotificationLevelEXT) -> ThermalLevel {
    match level {
        openxr_sys::PerfSettingsNotificationLevelEXT::WARNING => ThermalLevel::Warning,
        openxr_sys::PerfSettingsNotificationLevelEXT::IMPAIRED => ThermalLevel::Impaired,
        _ => ThermalLevel::Normal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openxr_sys::{
        PerfSettingsDomainEXT, PerfSettingsLevelEXT, PerfSettingsNotificationLevelEXT,
    };

    #[test]
    fn each_domain_keeps_its_own_name() {
        assert_eq!(
            to_domain(PerformanceDomain::Cpu),
            PerfSettingsDomainEXT::CPU
        );
        assert_eq!(
            to_domain(PerformanceDomain::Gpu),
            PerfSettingsDomainEXT::GPU
        );
    }

    #[test]
    fn each_hint_keeps_its_own_level() {
        assert_eq!(
            to_level(PerformanceLevel::PowerSavings),
            PerfSettingsLevelEXT::POWER_SAVINGS
        );
        assert_eq!(
            to_level(PerformanceLevel::SustainedLow),
            PerfSettingsLevelEXT::SUSTAINED_LOW
        );
        assert_eq!(
            to_level(PerformanceLevel::SustainedHigh),
            PerfSettingsLevelEXT::SUSTAINED_HIGH
        );
        assert_eq!(
            to_level(PerformanceLevel::Boost),
            PerfSettingsLevelEXT::BOOST
        );
    }

    #[test]
    fn a_notification_level_newer_than_this_crate_is_the_quiet_one() {
        // The raw type is a newtype, so a runtime can answer with a number the extension did not define when
        // this crate was written. The measurement beside it is still worth reading, so the level does not
        // turn an answer into an error.
        assert_eq!(
            thermal_level(PerfSettingsNotificationLevelEXT::NORMAL),
            ThermalLevel::Normal
        );
        assert_eq!(
            thermal_level(PerfSettingsNotificationLevelEXT::WARNING),
            ThermalLevel::Warning
        );
        assert_eq!(
            thermal_level(PerfSettingsNotificationLevelEXT::IMPAIRED),
            ThermalLevel::Impaired
        );
        assert_eq!(
            thermal_level(PerfSettingsNotificationLevelEXT::from_raw(1234)),
            ThermalLevel::Normal
        );
    }
}
