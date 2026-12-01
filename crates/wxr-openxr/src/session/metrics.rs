//! What the runtime itself counts, one frame at a time - `XR_META_performance_metrics`.
//!
//! The thermal extension beside this one answers how close the hardware is to throttling; this one answers
//! what the frame is costing before it gets there. A runtime that implements it counts things - time spent
//! in the app on the CPU and on the GPU, utilisation, clock rates, how long the compositor took - and names
//! every one of them with a path. The app enumerates the names, switches the counting on, and reads the
//! numbers it cares about once a frame.
//!
//! The vocabulary is this backend's rather than the core's for the same reason the thermal one is: WebXR has
//! no counters, and CompositorServices reports through Instruments rather than through an API a frame loop
//! can read. A renderer on either of those platforms has nothing to translate these into.
//!
//! Three things about the extension shape the calls here:
//!
//! * **The paths are the runtime's, not this crate's.** Nothing is hardcoded: a caller asks
//!   [`metric_paths`](OpenXrSession::metric_paths) and picks from what it gets. The strings are what the
//!   runtime uses in its own documentation and its own tooling, so logging one is the useful thing to do
//!   with it.
//! * **Counting is off until it is asked for.** The specification requires a query while the system is
//!   disabled to fail with `XR_ERROR_VALIDATION_FAILURE`, and a counter the runtime does not have is
//!   `XR_ERROR_PATH_UNSUPPORTED`. Which state a session starts in is not stated, so
//!   [`metrics_enabled`](OpenXrSession::metrics_enabled) asks rather than assumes.
//! * **A counter may have no value on a given frame.** Each reading carries a unit and a number, and the
//!   number is either an integer or a float - the flags say which - and a counter that was not measured this
//!   frame has neither. That is [`None`](Option), not a zero: a GPU utilisation of `0.0` is a real answer,
//!   and a renderer that plots one it did not measure is drawing a lie.
//!
//! Counting has a cost, so enabling it is a decision the app makes for a reason - a settings screen, a
//! benchmark, a log line when frames start slipping - rather than something this backend switches on at
//! startup for every session.

use super::*;

/// What a counter's number is measured in, `XrPerformanceMetricsCounterUnitMETA`.
///
/// `Generic` is the extension's own "unspecified": a count, a ratio, whatever the counter's path says it is.
/// A unit newer than this crate is [`Other`](Self::Other) rather than `Generic`, because the two are
/// different facts - one is the runtime declining to name a unit, the other is this crate not knowing it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MetricUnit {
    /// No unit: the number is a count, or whatever the counter's own documentation says.
    Generic,
    /// Percent.
    Percentage,
    /// Milliseconds.
    Milliseconds,
    /// Bytes.
    Bytes,
    /// Hertz.
    Hertz,
    /// A unit the extension defines and this crate does not name.
    Other,
}

/// The number a counter reported, in whichever of the two forms the runtime marked valid.
///
/// The extension carries both an integer and a float so that a counter can be reported without a lossy
/// conversion; a runtime sets one of them and leaves the other alone.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MetricValue {
    /// The counter's integer value.
    Uint(u32),
    /// The counter's floating-point value.
    Float(f32),
}

/// One counter's reading, `XrPerformanceMetricsCounterMETA`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Metric {
    /// What the number is measured in.
    pub unit: MetricUnit,
    /// The number itself.
    pub value: MetricValue,
}

impl OpenXrSession {
    /// Every counter this runtime can report, as the paths it names them by - which is
    /// `xrEnumeratePerformanceMetricsCounterPathsMETA`.
    ///
    /// The list is fixed for the instance's whole life, so a caller that wants to show it or log it once can.
    /// The paths are the runtime's own strings and this crate never interprets them; the number beside a path
    /// is read back through [`metric`](Self::metric) with the same string.
    ///
    /// `Unsupported` when the instance was not made with `XR_META_performance_metrics`, which is the one
    /// case where there is no list to ask for.
    pub fn metric_paths(&self) -> Result<Vec<String>, wxr::Error> {
        let table = self
            .instance
            .exts()
            .meta_performance_metrics
            .as_ref()
            .ok_or_else(|| wxr::Error::Unsupported("performance metrics".into()))?;

        // The size query: zero capacity with no array is how the specification asks for the count, and the
        // paths it writes are interned rather than characters, so they are converted one at a time below.
        let mut count = 0u32;
        // SAFETY: the instance is live for this borrow, and a null array with zero capacity is the query the
        // specification defines rather than a buffer the runtime may write through.
        let result = unsafe {
            (table.enumerate_performance_metrics_counter_paths)(
                self.instance.as_raw(),
                0,
                &mut count,
                std::ptr::null_mut(),
            )
        };
        if result != openxr_sys::Result::SUCCESS {
            return Err(wxr::Error::Rejected(format!("{result:?}").into()));
        }
        if count == 0 {
            return Ok(Vec::new());
        }

        // The value is only a placeholder for the runtime to overwrite, and every slot the call leaves is
        // trimmed below rather than kept as the placeholder.
        let mut raw = vec![openxr_sys::Path::NULL; count as usize];
        let mut written = count;
        // SAFETY: the array has the capacity just asked for, and the count is a live out-parameter.
        let result = unsafe {
            (table.enumerate_performance_metrics_counter_paths)(
                self.instance.as_raw(),
                count,
                &mut written,
                raw.as_mut_ptr(),
            )
        };
        if result != openxr_sys::Result::SUCCESS {
            return Err(wxr::Error::Rejected(format!("{result:?}").into()));
        }
        raw.truncate(written as usize);

        let mut paths = Vec::with_capacity(raw.len());
        for path in raw {
            // A path the runtime just enumerated is one it can spell, so a failure here is the runtime
            // contradicting itself rather than an app asking for something impossible.
            let name = self
                .instance
                .path_to_string(path)
                .map_err(|error| wxr::Error::Rejected(format!("{error:?}").into()))?;
            paths.push(name);
        }
        Ok(paths)
    }

    /// Switch the runtime's counting on or off, which is `xrSetPerformanceMetricsStateMETA`.
    ///
    /// On is what a query needs - the specification says a query while the system is disabled is an error -
    /// and off is how the app stops paying for numbers it no longer reads. The extension does not say which
    /// state a session starts in, so a caller that cares asks
    /// [`metrics_enabled`](OpenXrSession::metrics_enabled) rather than assuming either.
    ///
    /// `Unsupported` when the instance was not made with `XR_META_performance_metrics`.
    pub fn set_metrics_enabled(&self, enabled: bool) -> Result<(), wxr::Error> {
        let table = self
            .instance
            .exts()
            .meta_performance_metrics
            .as_ref()
            .ok_or_else(|| wxr::Error::Unsupported("performance metrics".into()))?;
        let state = openxr_sys::PerformanceMetricsStateMETA {
            ty: openxr_sys::PerformanceMetricsStateMETA::TYPE,
            next: std::ptr::null(),
            enabled: enabled.into(),
        };
        // SAFETY: the session is live for this borrow, the state is a live input structure with its header
        // filled in, and the table was loaded for this instance.
        let result =
            unsafe { (table.set_performance_metrics_state)(self.session.as_raw(), &state) };
        if result != openxr_sys::Result::SUCCESS {
            return Err(wxr::Error::Rejected(format!("{result:?}").into()));
        }
        Ok(())
    }

    /// Whether the runtime is counting right now, which is `xrGetPerformanceMetricsStateMETA`.
    ///
    /// `true` after a successful [`set_metrics_enabled(true)`](OpenXrSession::set_metrics_enabled), and
    /// the runtime's own answer rather than this backend's memory of the call - a runtime that declined to
    /// start reading counters is one whose queries would fail.
    ///
    /// `Unsupported` when the instance was not made with `XR_META_performance_metrics`.
    pub fn metrics_enabled(&self) -> Result<bool, wxr::Error> {
        let table = self
            .instance
            .exts()
            .meta_performance_metrics
            .as_ref()
            .ok_or_else(|| wxr::Error::Unsupported("performance metrics".into()))?;
        let mut state = openxr_sys::PerformanceMetricsStateMETA {
            ty: openxr_sys::PerformanceMetricsStateMETA::TYPE,
            next: std::ptr::null(),
            enabled: false.into(),
        };
        // SAFETY: the session is live for this borrow, the state is a live out-structure with its header
        // filled in, and the table was loaded for this instance.
        let result =
            unsafe { (table.get_performance_metrics_state)(self.session.as_raw(), &mut state) };
        if result != openxr_sys::Result::SUCCESS {
            return Err(wxr::Error::Rejected(format!("{result:?}").into()));
        }
        Ok(state.enabled.into())
    }

    /// Read one counter, which is `xrQueryPerformanceMetricsCounterMETA`.
    ///
    /// `path` is one of the strings [`metric_paths`](OpenXrSession::metric_paths) returned; the runtime
    /// answers `XR_ERROR_PATH_UNSUPPORTED` for anything else, which this reports as
    /// [`Unsupported`](wxr::Error::Unsupported). Counting has to be on first - see
    /// [`set_metrics_enabled`](OpenXrSession::set_metrics_enabled) - and a query while it is off is the
    /// runtime's `XR_ERROR_VALIDATION_FAILURE`.
    ///
    /// `Ok(None)` when the counter is real but had no value this frame, which the extension allows: not
    /// every counter is measured every frame, and a missing reading is not a zero.
    pub fn metric(&self, path: &str) -> Result<Option<Metric>, wxr::Error> {
        let table = self
            .instance
            .exts()
            .meta_performance_metrics
            .as_ref()
            .ok_or_else(|| wxr::Error::Unsupported("performance metrics".into()))?;
        // A string the runtime's interner has never seen gets a new id rather than an error, so this only
        // fails on text a path cannot be - which is the app's mistake, not the runtime's.
        let raw = self
            .instance
            .string_to_path(path)
            .map_err(|error| wxr::Error::Rejected(format!("{error:?}").into()))?;
        let mut counter = openxr_sys::PerformanceMetricsCounterMETA {
            ty: openxr_sys::PerformanceMetricsCounterMETA::TYPE,
            next: std::ptr::null(),
            counter_flags: openxr_sys::PerformanceMetricsCounterFlagsMETA::EMPTY,
            counter_unit: openxr_sys::PerformanceMetricsCounterUnitMETA::GENERIC,
            uint_value: 0,
            float_value: 0.0,
        };
        // SAFETY: the session is live for this borrow, the counter is a live out-structure with its header
        // filled in, and the table was loaded for this instance.
        let result = unsafe {
            (table.query_performance_metrics_counter)(self.session.as_raw(), raw, &mut counter)
        };
        match result {
            openxr_sys::Result::SUCCESS => Ok(read_counter(&counter)),
            openxr_sys::Result::ERROR_PATH_UNSUPPORTED => Err(wxr::Error::Unsupported(
                format!("the counter path {path:?}").into(),
            )),
            other => Err(wxr::Error::Rejected(format!("{other:?}").into())),
        }
    }
}

/// One reading, or `None` when the runtime marked neither number valid.
///
/// `ANY_VALUE_VALID` is the pair of the two specific bits rather than a third source of a number, so it is
/// not consulted: a runtime that set only it would be saying a value exists without saying which, and
/// guessing a float from it would put a number where the runtime put none.
fn read_counter(counter: &openxr_sys::PerformanceMetricsCounterMETA) -> Option<Metric> {
    let flags = counter.counter_flags;
    let value = if flags.contains(openxr_sys::PerformanceMetricsCounterFlagsMETA::FLOAT_VALUE_VALID)
    {
        MetricValue::Float(counter.float_value)
    } else if flags.contains(openxr_sys::PerformanceMetricsCounterFlagsMETA::UINT_VALUE_VALID) {
        MetricValue::Uint(counter.uint_value)
    } else {
        return None;
    };
    Some(Metric {
        unit: from_unit(counter.counter_unit),
        value,
    })
}

/// This crate's name for a unit, or `Other` when the raw value is one it does not know.
fn from_unit(unit: openxr_sys::PerformanceMetricsCounterUnitMETA) -> MetricUnit {
    match unit {
        openxr_sys::PerformanceMetricsCounterUnitMETA::GENERIC => MetricUnit::Generic,
        openxr_sys::PerformanceMetricsCounterUnitMETA::PERCENTAGE => MetricUnit::Percentage,
        openxr_sys::PerformanceMetricsCounterUnitMETA::MILLISECONDS => MetricUnit::Milliseconds,
        openxr_sys::PerformanceMetricsCounterUnitMETA::BYTES => MetricUnit::Bytes,
        openxr_sys::PerformanceMetricsCounterUnitMETA::HERTZ => MetricUnit::Hertz,
        _ => MetricUnit::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openxr_sys::{
        PerformanceMetricsCounterFlagsMETA as Flags, PerformanceMetricsCounterUnitMETA as Unit,
    };

    /// A counter with the unit and flags under test, and a value in each field so that reading the wrong one
    /// is visible.
    fn counter(unit: Unit, flags: Flags) -> openxr_sys::PerformanceMetricsCounterMETA {
        openxr_sys::PerformanceMetricsCounterMETA {
            ty: openxr_sys::PerformanceMetricsCounterMETA::TYPE,
            next: std::ptr::null(),
            counter_flags: flags,
            counter_unit: unit,
            uint_value: 7,
            float_value: 0.25,
        }
    }

    #[test]
    fn a_float_reading_keeps_its_own_number() {
        let reading = read_counter(&counter(Unit::PERCENTAGE, Flags::FLOAT_VALUE_VALID))
            .expect("a float value is a reading");
        assert_eq!(reading.unit, MetricUnit::Percentage);
        assert_eq!(reading.value, MetricValue::Float(0.25));
    }

    #[test]
    fn an_integer_reading_keeps_its_own_number() {
        let reading = read_counter(&counter(Unit::BYTES, Flags::UINT_VALUE_VALID))
            .expect("an integer value is a reading");
        assert_eq!(reading.unit, MetricUnit::Bytes);
        assert_eq!(reading.value, MetricValue::Uint(7));
    }

    #[test]
    fn a_frame_with_no_value_is_not_a_zero() {
        // The extension allows a counter to have no value on a given frame. Reporting zero would be a
        // measurement this backend never made.
        assert_eq!(read_counter(&counter(Unit::HERTZ, Flags::EMPTY)), None);
        assert_eq!(
            read_counter(&counter(Unit::HERTZ, Flags::ANY_VALUE_VALID)),
            None
        );
    }

    #[test]
    fn both_values_valid_prefer_the_float() {
        // A counter that fits both forms is more precise as a float, which is the form the runtime's own
        // tooling reports.
        let reading = read_counter(&counter(
            Unit::MILLISECONDS,
            Flags::FLOAT_VALUE_VALID | Flags::UINT_VALUE_VALID,
        ))
        .expect("both values are a reading");
        assert_eq!(reading.value, MetricValue::Float(0.25));
    }

    #[test]
    fn every_named_unit_keeps_its_name() {
        assert_eq!(from_unit(Unit::GENERIC), MetricUnit::Generic);
        assert_eq!(from_unit(Unit::PERCENTAGE), MetricUnit::Percentage);
        assert_eq!(from_unit(Unit::MILLISECONDS), MetricUnit::Milliseconds);
        assert_eq!(from_unit(Unit::BYTES), MetricUnit::Bytes);
        assert_eq!(from_unit(Unit::HERTZ), MetricUnit::Hertz);
    }

    #[test]
    fn a_unit_newer_than_this_crate_is_not_a_generic_one() {
        assert_eq!(from_unit(Unit::from_raw(1234)), MetricUnit::Other);
    }
}
