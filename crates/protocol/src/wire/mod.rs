//! Wire types shared by the server and clients, grouped by concern.
use crate::{
    ActorId, ActorTarget, DoorTarget, HoldTarget, ItemTarget, StreamContext, StreamCursor,
    TrapTarget,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

mod envelope;
pub use envelope::*;
mod ids;
pub use ids::*;
mod intention;
pub use intention::*;
mod action;
pub use action::*;
mod observation;
pub use observation::*;
mod item;
pub use item::*;
mod combat;
pub use combat::*;
mod effect;
pub use effect::*;
mod cell;
pub use cell::*;
mod rogue_report;
pub use rogue_report::*;
mod history;
pub use history::*;

pub const PROTOCOL_VERSION: u32 = 91;
/// The maximum disclosed primary strike ordinal plus one.
pub const MAX_SEQUENCE_STRIKES: u16 = 16;

// Hot views omit fields that hold their default (false, zero, empty, absent);
// a missing field means that default, and unknown fields are still rejected.
pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}
pub(crate) fn is_zero_u8(value: &u8) -> bool {
    *value == 0
}

// `Option` fields normally accept omission. Current-only envelopes require an
// explicit null instead, so old payloads cannot silently acquire new semantics.
pub(crate) fn required_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}
#[cfg(test)]
mod snapshot_capability_tests {
    use super::*;

    #[test]
    fn snapshot_identity_is_bounded_and_legacy_state_anchor_is_rejected() {
        let id: SnapshotId = serde_json::from_str("\"opaque-issued-snapshot\"").unwrap();
        assert!(id.is_valid());
        for bad in [String::new(), "x".repeat(129), "bad\nidentity".into()] {
            assert!(serde_json::from_value::<SnapshotId>(serde_json::json!(bad)).is_err());
        }
        let anchor = Anchor::State { snapshot: id };
        let encoded = serde_json::to_value(&anchor).unwrap();
        assert_eq!(serde_json::from_value::<Anchor>(encoded).unwrap(), anchor);
        assert!(serde_json::from_value::<Anchor>(
            serde_json::json!({"type":"state","revision":"1"})
        )
        .is_err());
        assert!(AccessRole::Spectator.permits(&Request::Observe));
    }
}

#[cfg(test)]
mod spatial_effect_wire_tests {
    #[test]
    fn appearance_description_is_strict_cosmetic_and_bounded() {
        use crate::EffectPresentation;
        let valid = serde_json::json!({
            "form": "missile", "visual": "neutral", "style": "weapon.flight",
            "object": {"name": "arrow", "asset": "weapon.arrow",
                       "kind": {"kind": "item", "class": "weapon"}}
        });
        let descriptor: EffectPresentation = serde_json::from_value(valid.clone()).unwrap();
        assert_eq!(serde_json::to_value(&descriptor).unwrap(), valid);
        for field in ["form", "visual", "style", "object"] {
            let mut missing = valid.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<EffectPresentation>(missing).is_err());
        }
        for style in ["", "../secret", "https://asset.invalid", "Upper", "a..b"] {
            let mut invalid = valid.clone();
            invalid["style"] = style.into();
            assert!(serde_json::from_value::<EffectPresentation>(invalid).is_err());
        }
        let mut invalid = valid.clone();
        invalid["style"] = "x".repeat(81).into();
        assert!(serde_json::from_value::<EffectPresentation>(invalid).is_err());
        let mut invalid = valid.clone();
        invalid["object"]["charges"] = 7.into();
        assert!(serde_json::from_value::<EffectPresentation>(invalid).is_err());
        let mut invalid = valid.clone();
        invalid["form"] = "cloud".into();
        assert!(serde_json::from_value::<EffectPresentation>(invalid).is_err());
        let mut generic = valid;
        generic["object"] = serde_json::Value::Null;
        generic["style"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<EffectPresentation>(generic).is_ok());
    }

    use super::*;
    #[test]
    fn authoritative_effect_round_trips_without_world_coordinates() {
        let event = CombatEventView::Effect {
            caster: None,
            ability: None,
            tick: 9_007_199_254_740_993,
            timing: EffectTiming::Instant,
            presentation: crate::EffectPresentation::neutral(EffectAppearance::Bolt),
            anchors: vec![EffectAnchor {
                key: "a".repeat(40),
                position: Position { x: 0, y: 1, z: 0 },
            }],
            delivery: EffectDelivery::Ray,
            cue: EffectCue::Neutral,
            segments: vec![
                vec![Position { x: 0, y: 1, z: 0 }],
                vec![Position { x: 3, y: 1, z: 0 }],
            ],
        };
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["tick"], "9007199254740993");
        assert_eq!(value["timing"], "instant");
        assert_eq!(value["presentation"]["form"], "bolt");
        assert_eq!(
            serde_json::from_value::<CombatEventView>(value.clone()).unwrap(),
            event
        );
        assert!(event.valid_effect(u64::MAX));
        assert!(!event.valid_effect(1));
        for field in [
            "caster",
            "ability",
            "tick",
            "timing",
            "presentation",
            "anchors",
            "segments",
        ] {
            let mut invalid = value.clone();
            invalid.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<CombatEventView>(invalid).is_err(),
                "{field}"
            );
        }
        for anchors in [
            serde_json::json!([]),
            serde_json::json!([{"key":"a".repeat(40),"position":{"x":99,"y":0,"z":0}}]),
            serde_json::json!([{"key":"", "position":{"x":0,"y":1,"z":0}}]),
            serde_json::json!([{"key":"a".repeat(40),"position":{"x":0,"y":1,"z":0}}, {"key":"b".repeat(40),"position":{"x":0,"y":1,"z":0}}]),
        ] {
            let mut invalid = value.clone();
            invalid["anchors"] = anchors;
            assert!(!serde_json::from_value::<CombatEventView>(invalid)
                .unwrap()
                .valid_effect(u64::MAX));
        }
        let mut empty = value.clone();
        empty["segments"] = serde_json::json!([]);
        assert!(serde_json::from_value::<CombatEventView>(empty).is_err());
        let mut leaked = value;
        leaked["cue"] = serde_json::json!("fire");
        assert!(!serde_json::from_value::<CombatEventView>(leaked)
            .unwrap()
            .valid_effect(u64::MAX));
    }
    #[test]
    fn travelling_effect_segments_require_contiguous_disclosed_points() {
        let at = |x| Position { x, y: 0, z: 0 };
        let make = |delivery, points: Vec<Position>| CombatEventView::Effect {
            caster: None,
            ability: None,
            tick: 1,
            timing: EffectTiming::Instant,
            presentation: crate::EffectPresentation::neutral(EffectAppearance::Bolt),
            delivery,
            cue: EffectCue::Neutral,
            anchors: vec![EffectAnchor {
                key: "a".repeat(40),
                position: points[0],
            }],
            segments: vec![points],
        };
        for delivery in [EffectDelivery::Ray, EffectDelivery::Projectile] {
            assert!(make(delivery, vec![at(0), at(1), at(1), at(0)]).valid_effect(1));
            assert!(!make(delivery, vec![at(0), at(2)]).valid_effect(1));
            assert!(!make(delivery, vec![at(i32::MIN), at(i32::MAX)]).valid_effect(1));
            let invalid = serde_json::to_value(make(delivery, vec![at(0), at(2)])).unwrap();
            assert!(!serde_json::from_value::<CombatEventView>(invalid)
                .unwrap()
                .valid_effect(1));
        }
        assert!(make(EffectDelivery::Area, vec![at(0), at(9)]).valid_effect(1));
    }
}
