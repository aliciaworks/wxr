//! Which accessory this is, beyond how it looks and the session that saw it - `ar_accessory_get_identifier`.
//!
//! [`wxr::InputId`] names a source the way WebXR names one: a number this backend hands out, stable while
//! the session runs and meaningless once it ends. An accessory's identifier is the platform's own name for
//! the hardware: a UUID that survives a session, so a game that saves a controller layout by it finds the
//! same pad the next time it is connected.
//!
//! It lives here and not in the core because it is a fact only this platform has: OpenXR's actions name
//! interactions rather than devices, and WebXR's gamepads have no stable hardware identity. A hand has none
//! either, and neither has a controller whose accessory has not loaded yet - the first is the platform's
//! answer and the second is this frame's, the same two absences as the accessory's name and model.

use std::fmt;

use objc2_ar_kit::ar_accessory_t;

/// ARKit's own name for one physical accessory: sixteen bytes, the UUID `ar_accessory_get_identifier` fills.
///
/// Not an [`wxr::AnchorId`]: an anchor names a place in the world and an accessory names the hardware in the
/// wearer's hand. The bytes are the platform's and stay the same across sessions; a caller that wants the
/// usual text form gets it from `Display`, and one writing the bytes down takes [`AccessoryId::as_bytes`].
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct AccessoryId([u8; 16]);

impl AccessoryId {
    /// The platform's own sixteen bytes.
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// The bytes, for a caller that is writing one down.
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

impl fmt::Display for AccessoryId {
    /// The hyphenated lowercase form, which is how a UUID is usually written and how a caller would save it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, byte) in self.0.iter().enumerate() {
            if matches!(index, 4 | 6 | 8 | 10) {
                f.write_str("-")?;
            }
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

// Debug is the display form in brackets, for the same reason a UUID is not much use as decimal bytes.
impl fmt::Debug for AccessoryId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AccessoryId({self})")
    }
}

/// Read the identifier ARKit assigned to an accessory, once, while it is live.
///
/// # Safety
///
/// `accessory` must be a live accessory object from the generated crate.
pub(super) unsafe fn of(accessory: &ar_accessory_t) -> AccessoryId {
    let mut bytes = [0u8; 16];
    // SAFETY: the caller guarantees the accessory is live, and ARKit fills all sixteen bytes of the out
    // parameter.
    unsafe { ar_accessory_t::identifier(accessory, &mut bytes) };
    AccessoryId(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes and the text are the same name, grouped the way a UUID is usually written.
    #[test]
    fn the_usual_grouping_is_a_uuid() {
        let bytes = [
            0x8f, 0x14, 0xe4, 0x5f, 0xce, 0xea, 0x46, 0x7f, 0xa6, 0x7b, 0x3c, 0x9d, 0x3b, 0x3f,
            0x2a, 0x01,
        ];
        let id = AccessoryId::from_bytes(bytes);
        assert_eq!(id.as_bytes(), &bytes);
        assert_eq!(id.to_string(), "8f14e45f-ceea-467f-a67b-3c9d3b3f2a01");
        assert_eq!(
            format!("{id:?}"),
            "AccessoryId(8f14e45f-ceea-467f-a67b-3c9d3b3f2a01)"
        );
    }
}
