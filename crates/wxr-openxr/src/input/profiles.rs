//! What each interaction profile offers, and what a suggestion for it has to be made of.
//!
//! `xrSuggestInteractionProfileBindings` is all-or-nothing: one binding to a path the profile does not have
//! is the whole profile refused, and a refused profile binds nothing at all. That is why this is a table and
//! not one list of paths applied to every profile - a simple controller has no trigger, an Oculus Touch has
//! no click on its trigger, and suggesting either costs the profile every binding it would have had.
//!
//! The controller profiles named here are the ones Chromium suggests, plus the Vive controller: the set that
//! the runtimes behind most headsets recognise. A controller outside the table is not a controller with no
//! input - the runtime falls back to the simple controller, which is why that one is first and why every
//! runtime has to understand it.
//!
//! The two hand profiles are the same idea for a hand: a pinch is the select and a grasp is the squeeze. They
//! are not in the fallback, because a profile an extension defines is a path the runtime only knows while
//! that extension is enabled - so a row that needs one is only suggested on an instance that took it.

use openxr as xr;

use super::{Hand, Hands};

mod table;

use table::{Control, PROFILES};

/// Tell the runtime what each action would mean on each profile.
///
/// A failure is logged rather than discarded. The call binds a whole profile or none of it, so a rejection
/// leaves every button on that controller dead - which shows up as "the trigger does nothing on this
/// headset" and gives nobody anything to go on.
pub(super) fn suggest(instance: &xr::Instance, hands: &Hands, input: crate::InputExtensions) {
    for profile in PROFILES
        .iter()
        .filter(|profile| profile.requires.enabled(input))
    {
        let Ok(path) = instance.string_to_path(profile.path) else {
            continue;
        };
        let mut bindings = Vec::new();
        for hand in &hands.hands {
            let side = match hand.handedness {
                wxr::Handedness::Left => "left",
                _ => "right",
            };
            for &(control, subpath, sides) in profile.entries {
                if sides.has(hand.handedness) {
                    hand.bind(instance, side, control, subpath, &mut bindings);
                }
            }
        }
        if let Err(error) = instance.suggest_interaction_profile_bindings(path, &bindings) {
            log::warn!(
                "wxr-openxr: the runtime refused {}: {error:?}",
                profile.path
            );
        }
    }
}

impl Hand {
    /// Add this control on this hand, if the runtime knows the path.
    ///
    /// A path the runtime does not know is skipped rather than suggested: the suggestion would fail for the
    /// whole profile, and the profile is worth more than the one binding.
    fn bind<'a>(
        &'a self,
        instance: &xr::Instance,
        side: &str,
        control: Control,
        subpath: &str,
        bindings: &mut Vec<xr::Binding<'a>>,
    ) {
        let full = format!("/user/hand/{side}{subpath}");
        let Ok(path) = instance.string_to_path(&full) else {
            return;
        };
        bindings.push(match control {
            Control::Grip => xr::Binding::new(&self.grip_action, path),
            Control::Aim => xr::Binding::new(&self.aim_action, path),
            Control::Select => xr::Binding::new(&self.select, path),
            Control::Squeeze => xr::Binding::new(&self.squeeze, path),
            Control::SqueezeValue => xr::Binding::new(&self.squeeze_value, path),
            Control::Menu => xr::Binding::new(&self.menu, path),
            Control::Trigger => xr::Binding::new(&self.trigger, path),
            Control::SelectValue => xr::Binding::new(&self.select_value, path),
            Control::Thumbstick => xr::Binding::new(&self.thumbstick, path),
            Control::ThumbstickClick => xr::Binding::new(&self.thumbstick_click, path),
            Control::Haptic => match &self.haptic {
                Some(haptic) => xr::Binding::new(haptic, path),
                // The action was never made because the runtime has no haptics, so there is nothing to
                // bind - and a suggestion naming an action the instance does not have would be refused.
                None => return,
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::table::Requires;
    use super::*;

    /// The path is the specification's, and the plural is the part that matters: a runtime knows
    /// `/interaction_profiles/...` and has never heard of a `/interaction_profile/...`.
    #[test]
    fn every_profile_is_named_as_the_specification_names_it() {
        for profile in PROFILES {
            assert!(
                profile.path.starts_with("/interaction_profiles/"),
                "{}",
                profile.path
            );
        }
    }

    /// Every subpath is an input or an output, because that is all a hand has.
    #[test]
    fn every_binding_is_an_input_or_an_output() {
        for profile in PROFILES {
            for &(_, subpath, _) in profile.entries {
                assert!(
                    subpath.starts_with("/input/") || subpath.starts_with("/output/"),
                    "{}: {subpath}",
                    profile.path
                );
            }
        }
    }

    /// Every profile whose stick is a stick has a click on it, because the controller's stick is one of the
    /// controls the core speaks and a table that bound the axes and not the press would leave half of it dead.
    #[test]
    fn every_stick_is_a_button() {
        for profile in PROFILES {
            let has_stick = profile
                .entries
                .iter()
                .any(|&(control, _, _)| control == Control::Thumbstick);
            if !has_stick {
                continue;
            }
            assert!(
                profile
                    .entries
                    .iter()
                    .any(|&(control, _, _)| control == Control::ThumbstickClick),
                "{} has a stick with no click",
                profile.path
            );
        }
    }

    /// A profile an extension defines is only a path while that extension is enabled, and one extension is
    /// not another.
    #[test]
    fn an_extension_profile_needs_its_own_extension() {
        let none = crate::InputExtensions::default();
        for requires in [
            Requires::ExtHand,
            Requires::MsftHand,
            Requires::SamsungOdyssey,
            Requires::HpMixedReality,
            Requires::ViveCosmos,
            Requires::TouchPlus,
            Requires::TouchPro,
        ] {
            assert!(!requires.enabled(none), "{requires:?} with no extension");
        }
        let ext = crate::InputExtensions {
            ext_hand: true,
            ..none
        };
        assert!(Requires::ExtHand.enabled(ext));
        assert!(!Requires::MsftHand.enabled(ext));
        assert!(Requires::Nothing.enabled(none));
    }

    /// Two rows for one path would be two suggestions for the same controller, and the second would be
    /// wasted - or, worse, a copy of the first with half its entries.
    #[test]
    fn every_profile_is_named_once() {
        for (index, profile) in PROFILES.iter().enumerate() {
            assert!(
                !PROFILES[index + 1..]
                    .iter()
                    .any(|other| other.path == profile.path),
                "{} is in the table twice",
                profile.path
            );
        }
    }

    /// A controller with no grip pose or no aim pose would be a controller that cannot be pointed at
    /// anything, and every profile here has both.
    #[test]
    fn every_profile_has_a_grip_and_an_aim() {
        for profile in PROFILES {
            for control in [Control::Grip, Control::Aim] {
                assert!(
                    profile.entries.iter().any(|entry| entry.0 == control),
                    "{} has no {control:?}",
                    profile.path
                );
            }
        }
    }
}
