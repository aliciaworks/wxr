//! The profiles worth suggesting, and what each of them has.
//!
//! Split from the suggestion below for the reason the suggestion is a separate file: this is data, and a
//! table this size makes the code that reads it hard to find. The visibility is `pub(super)` because the
//! suggestion is the only thing that reads it, and the two live next to each other.

/// Which of the set's actions a subpath drives.
///
/// The action types are the reason this is an enum and not the binding itself: a binding is typed by the
/// action it was made for, so a list holding them would have to be one of the four types. A control names
/// what the action is about, and `Hand::bind` is the one place that knows its type.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Control {
    /// Where the hand is held.
    Grip,
    /// Where it points.
    Aim,
    /// The main button.
    Select,
    /// The grip button.
    Squeeze,
    /// A menu or system button.
    Menu,
    /// The analogue trigger, the same control `Select` is on most controllers.
    Trigger,
    /// The analogue select, which is a tracked hand's pinch and nothing a controller has.
    SelectValue,
    /// The analogue grip, the same control `Squeeze` is on some controllers.
    SqueezeValue,
    /// The stick.
    Thumbstick,
    /// The stick, pressed down.
    ThumbstickClick,
    /// The actuator.
    Haptic,
}

/// Which hands a component exists on.
///
/// Most are on both, but Oculus puts the menu button on the left controller only - its right one has a system
/// button, which is the runtime's - and a path naming the right hand's menu is not a component of that
/// profile. One such path takes the whole profile down with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Sides {
    Both,
    Left,
}

impl Sides {
    pub(super) fn has(self, handedness: wxr::Handedness) -> bool {
        match self {
            Sides::Both => true,
            Sides::Left => handedness == wxr::Handedness::Left,
        }
    }
}

/// One binding: what is bound, where, and on which hands.
pub(super) type Entry = (Control, &'static str, Sides);

/// What an instance has to have been made with for a profile to be a path at all.
///
/// A profile an extension defines is not a path a runtime knows until that extension is enabled, so
/// suggesting one anyway is a suggestion refused and a warning logged about a runtime that is behaving
/// exactly as it should. The core profiles need nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Requires {
    Nothing,
    ExtHand,
    MsftHand,
    SamsungOdyssey,
    HpMixedReality,
    ViveCosmos,
    TouchPlus,
    TouchPro,
}

impl Requires {
    /// Whether an instance made with these extensions knows this profile's path.
    pub(super) fn enabled(self, input: crate::InputExtensions) -> bool {
        match self {
            Requires::Nothing => true,
            Requires::ExtHand => input.ext_hand,
            Requires::MsftHand => input.msft_hand,
            Requires::SamsungOdyssey => input.samsung_odyssey,
            Requires::HpMixedReality => input.hp_mixed_reality,
            Requires::ViveCosmos => input.vive_cosmos,
            Requires::TouchPlus => input.touch_plus,
            Requires::TouchPro => input.touch_pro,
        }
    }
}

/// A profile, every part of this set that it can be bound to, and what makes it a path.
pub(super) struct Profile {
    /// The runtime's path for it, which is what the suggestion is made with.
    pub(super) path: &'static str,
    pub(super) requires: Requires,
    pub(super) entries: &'static [Entry],
}

/// The profiles worth suggesting, and what each of them has.
///
/// A grip pose, an aim pose and a haptic are in every one of them. The buttons, the stick and the analogue
/// trigger are what differ, and the differences are what this table is for.
pub(super) const PROFILES: &[Profile] = &[
    // The one every runtime must know, and the one it falls back to for a controller nothing here names. It
    // has a select and a menu and no trigger, no stick and no grip button.
    Profile {
        path: "/interaction_profiles/khr/simple_controller",
        requires: Requires::Nothing,
        entries: &[
            (Control::Grip, "/input/grip/pose", Sides::Both),
            (Control::Aim, "/input/aim/pose", Sides::Both),
            (Control::Select, "/input/select/click", Sides::Both),
            (Control::Menu, "/input/menu/click", Sides::Both),
            (Control::Haptic, "/output/haptic", Sides::Both),
        ],
    },
    // HTC's wand: a trigger that is also the select, a grip button of its own, and a trackpad where the
    // others have a stick - which is why the pad is what its `Thumbstick` is bound to, the core's one pair
    // of axes being whichever of the two a controller has.
    Profile {
        path: "/interaction_profiles/htc/vive_controller",
        requires: Requires::Nothing,
        entries: &[
            (Control::Grip, "/input/grip/pose", Sides::Both),
            (Control::Aim, "/input/aim/pose", Sides::Both),
            (Control::Select, "/input/trigger/click", Sides::Both),
            (Control::Squeeze, "/input/squeeze/click", Sides::Both),
            (Control::Menu, "/input/menu/click", Sides::Both),
            (Control::Trigger, "/input/trigger/value", Sides::Both),
            (Control::Thumbstick, "/input/trackpad", Sides::Both),
            (
                Control::ThumbstickClick,
                "/input/trackpad/click",
                Sides::Both,
            ),
            (Control::Haptic, "/output/haptic", Sides::Both),
        ],
    },
    // HTC's Cosmos: a trigger that is also the select, a grip button, and a menu on the left controller only
    // - the right one has the system button, which is the runtime's.
    Profile {
        path: "/interaction_profiles/htc/vive_cosmos_controller",
        requires: Requires::ViveCosmos,
        entries: &[
            (Control::Grip, "/input/grip/pose", Sides::Both),
            (Control::Aim, "/input/aim/pose", Sides::Both),
            (Control::Select, "/input/trigger/click", Sides::Both),
            (Control::Squeeze, "/input/squeeze/click", Sides::Both),
            (Control::Menu, "/input/menu/click", Sides::Left),
            (Control::Trigger, "/input/trigger/value", Sides::Both),
            (Control::Thumbstick, "/input/thumbstick", Sides::Both),
            (
                Control::ThumbstickClick,
                "/input/thumbstick/click",
                Sides::Both,
            ),
            (Control::Haptic, "/output/haptic", Sides::Both),
        ],
    },
    // Windows Mixed Reality: a grip button, a trigger with no click of its own, and both a stick and a pad.
    Profile {
        path: "/interaction_profiles/microsoft/motion_controller",
        requires: Requires::Nothing,
        entries: &[
            (Control::Grip, "/input/grip/pose", Sides::Both),
            (Control::Aim, "/input/aim/pose", Sides::Both),
            (Control::Squeeze, "/input/squeeze/click", Sides::Both),
            (Control::Menu, "/input/menu/click", Sides::Both),
            (Control::Trigger, "/input/trigger/value", Sides::Both),
            (Control::Thumbstick, "/input/thumbstick", Sides::Both),
            (
                Control::ThumbstickClick,
                "/input/thumbstick/click",
                Sides::Both,
            ),
            (Control::Haptic, "/output/haptic", Sides::Both),
        ],
    },
    // Samsung's Odyssey: the same shape as the Mixed Reality pad it grew out of - a grip button, a trigger
    // with no click of its own, and a stick beside a pad.
    Profile {
        path: "/interaction_profiles/samsung/odyssey_controller",
        requires: Requires::SamsungOdyssey,
        entries: &[
            (Control::Grip, "/input/grip/pose", Sides::Both),
            (Control::Aim, "/input/aim/pose", Sides::Both),
            (Control::Squeeze, "/input/squeeze/click", Sides::Both),
            (Control::Menu, "/input/menu/click", Sides::Both),
            (Control::Trigger, "/input/trigger/value", Sides::Both),
            (Control::Thumbstick, "/input/thumbstick", Sides::Both),
            (
                Control::ThumbstickClick,
                "/input/thumbstick/click",
                Sides::Both,
            ),
            (Control::Haptic, "/output/haptic", Sides::Both),
        ],
    },
    // HP's Reverb: an Odyssey with both of its controls analogue. The grip is a float and the trigger is
    // too, so neither has a click to bind.
    Profile {
        path: "/interaction_profiles/hp/mixed_reality_controller",
        requires: Requires::HpMixedReality,
        entries: &[
            (Control::Grip, "/input/grip/pose", Sides::Both),
            (Control::Aim, "/input/aim/pose", Sides::Both),
            (Control::SqueezeValue, "/input/squeeze/value", Sides::Both),
            (Control::Menu, "/input/menu/click", Sides::Both),
            (Control::Trigger, "/input/trigger/value", Sides::Both),
            (Control::Thumbstick, "/input/thumbstick", Sides::Both),
            (
                Control::ThumbstickClick,
                "/input/thumbstick/click",
                Sides::Both,
            ),
            (Control::Haptic, "/output/haptic", Sides::Both),
        ],
    },
    // The Touch controller: a trigger that is the select, a grip that is an analogue squeeze, and a menu on
    // the left hand only.
    Profile {
        path: "/interaction_profiles/oculus/touch_controller",
        requires: Requires::Nothing,
        entries: &[
            (Control::Grip, "/input/grip/pose", Sides::Both),
            (Control::Aim, "/input/aim/pose", Sides::Both),
            (Control::Menu, "/input/menu/click", Sides::Left),
            (Control::Trigger, "/input/trigger/value", Sides::Both),
            (Control::SqueezeValue, "/input/squeeze/value", Sides::Both),
            (Control::Thumbstick, "/input/thumbstick", Sides::Both),
            (
                Control::ThumbstickClick,
                "/input/thumbstick/click",
                Sides::Both,
            ),
            (Control::Haptic, "/output/haptic", Sides::Both),
        ],
    },
    // Quest 3's Touch Plus: the Touch controller with the extension that names it. The extra components that
    // extension adds - curl, slide, force, proximity - have no word in the core, and a binding is a path the
    // profile has, not every path it has: the ones here are the buttons the core speaks.
    Profile {
        path: "/interaction_profiles/meta/touch_controller_plus",
        requires: Requires::TouchPlus,
        entries: &[
            (Control::Grip, "/input/grip/pose", Sides::Both),
            (Control::Aim, "/input/aim/pose", Sides::Both),
            (Control::Menu, "/input/menu/click", Sides::Left),
            (Control::Trigger, "/input/trigger/value", Sides::Both),
            (Control::SqueezeValue, "/input/squeeze/value", Sides::Both),
            (Control::Thumbstick, "/input/thumbstick", Sides::Both),
            (
                Control::ThumbstickClick,
                "/input/thumbstick/click",
                Sides::Both,
            ),
            (Control::Haptic, "/output/haptic", Sides::Both),
        ],
    },
    // The Touch Pro, the same two hands with a stylus in one of them. Its base profile is the Touch's shape,
    // and the stylus components are the rest of what its extension adds.
    Profile {
        path: "/interaction_profiles/facebook/touch_controller_pro",
        requires: Requires::TouchPro,
        entries: &[
            (Control::Grip, "/input/grip/pose", Sides::Both),
            (Control::Aim, "/input/aim/pose", Sides::Both),
            (Control::Menu, "/input/menu/click", Sides::Left),
            (Control::Trigger, "/input/trigger/value", Sides::Both),
            (Control::SqueezeValue, "/input/squeeze/value", Sides::Both),
            (Control::Thumbstick, "/input/thumbstick", Sides::Both),
            (
                Control::ThumbstickClick,
                "/input/thumbstick/click",
                Sides::Both,
            ),
            (Control::Haptic, "/output/haptic", Sides::Both),
        ],
    },
    // Valve's knuckles: the trigger has both a click and a value, the grip is analogue only, and the system
    // button is the runtime's rather than a game's.
    Profile {
        path: "/interaction_profiles/valve/index_controller",
        requires: Requires::Nothing,
        entries: &[
            (Control::Grip, "/input/grip/pose", Sides::Both),
            (Control::Aim, "/input/aim/pose", Sides::Both),
            (Control::Select, "/input/trigger/click", Sides::Both),
            (Control::Trigger, "/input/trigger/value", Sides::Both),
            (Control::SqueezeValue, "/input/squeeze/value", Sides::Both),
            (Control::Thumbstick, "/input/thumbstick", Sides::Both),
            (
                Control::ThumbstickClick,
                "/input/thumbstick/click",
                Sides::Both,
            ),
            (Control::Haptic, "/output/haptic", Sides::Both),
        ],
    },
    // A tracked hand, in Khronos' spelling: the pinch is the select and the grasp is the squeeze, both
    // analogue and neither with a digital side. There is no menu, no stick and no actuator, and the pose
    // that is held is the grip - a hand's aim is the other one.
    Profile {
        path: "/interaction_profiles/ext/hand_interaction_ext",
        requires: Requires::ExtHand,
        entries: &[
            (Control::Grip, "/input/grip/pose", Sides::Both),
            (Control::Aim, "/input/aim/pose", Sides::Both),
            (Control::SelectValue, "/input/pinch_ext/value", Sides::Both),
            (Control::SqueezeValue, "/input/grasp_ext/value", Sides::Both),
        ],
    },
    // Microsoft's spelling of the same two controls, and the older of the two extensions - the one a Windows
    // runtime is likelier to have. The names are plain because this profile predates the `_ext` suffix.
    Profile {
        path: "/interaction_profiles/microsoft/hand_interaction",
        requires: Requires::MsftHand,
        entries: &[
            (Control::Grip, "/input/grip/pose", Sides::Both),
            (Control::Aim, "/input/aim/pose", Sides::Both),
            (Control::SelectValue, "/input/select/value", Sides::Both),
            (Control::SqueezeValue, "/input/squeeze/value", Sides::Both),
        ],
    },
];
