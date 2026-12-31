//! Freeze local animation cues with the disclosed picture, before a later
//! observation changes the actor's location or equipment.
use crate::creatures::{GripSide, Move, ProjectileMotion};
use crate::{Happening, Position};
use bevy::prelude::IVec3;
use tor_client_3d_model::{ItemModel, Wearing};
use tor_protocol::{ActorTarget, EffectAppearance, EffectCue, EffectDelivery};

#[derive(Clone, Debug)]
pub(crate) struct Event {
    pub fact: Happening,
    pub release: Option<Release>,
}

impl From<Happening> for Event {
    fn from(fact: Happening) -> Self {
        Self {
            fact,
            release: None,
        }
    }
}

impl Event {
    pub fn lead(&self) -> f32 {
        if let Some(release) = self.release {
            return release.lead();
        }
        match &self.fact {
            Happening::Ability { id, strike, .. } if !is_projectile_ability(id) => {
                let motion = Move::for_ability(id, *strike);
                motion.duration() * motion.impact()
            }
            _ => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Release {
    pub actor: ActorTarget,
    pub origin: Position,
    pub facing: Option<f32>,
    pub motion: Move,
    /// Verify the actual launcher at playback, rather than animating an item
    /// that may have changed since these facts were disclosed.
    launcher: Option<(GripSide, ItemModel)>,
}

impl Release {
    pub fn lead(self) -> f32 {
        self.motion.duration() * self.motion.impact()
    }

    pub fn still_matches(self, cell: Position, wearing: &Wearing) -> bool {
        cell == self.origin
            && self.launcher.is_none_or(|(side, item)| {
                wearing.held_grips()[side.index()].is_some_and(|(model, _)| model == item)
            })
    }
}

pub(crate) fn is_projectile_ability(id: &str) -> bool {
    matches!(id, "rogue.launch" | "rogue.throw")
}

fn motion(id: &str, held: [Option<ItemModel>; 2]) -> (Move, Option<(GripSide, ItemModel)>) {
    let mut launchers = GripSide::ALL.into_iter().filter_map(|side| {
        held[side.index()]
            .filter(|item| matches!(item, ItemModel::Shortbow | ItemModel::Crossbow))
            .map(|item| (side, item))
    });
    let launcher = if id == "rogue.launch" {
        launchers.next().filter(|_| launchers.next().is_none())
    } else {
        None
    };
    let pose = match launcher {
        Some((side, item)) => ProjectileMotion::Launch(side, item),
        None if id == "rogue.throw" => ProjectileMotion::Toss,
        None => ProjectileMotion::Brace,
    };
    (Move::Projectile(pose), launcher)
}

/// Animate only a disclosed physical release from the representative body's
/// actual cell. Never bridge a hidden path segment or guess a launcher.
pub(crate) fn release_for(fact: &Happening, offset: IVec3) -> Option<Release> {
    let Happening::Effect {
        caster: Some(caster),
        source: Some(source),
        ability: Some(ability),
        presentation,
        delivery: EffectDelivery::Projectile,
        cue: EffectCue::Physical,
        segments,
        ..
    } = fact
    else {
        return None;
    };
    if !is_projectile_ability(&ability.id) || presentation.form != EffectAppearance::Missile {
        return None;
    }
    let first = segments.first()?;
    let origin = *first.first()?;
    if source.origin != origin {
        return None;
    }
    // Use precisely the first visible straight flight leg, including its
    // disclosed endpoint. Nothing connects two separate visible segments.
    let legs = tor_client_3d_model::playback::flight_legs(
        std::slice::from_ref(first),
        crate::creatures::MISSILE_CELLS_PER_SECOND,
    );
    let leg = legs.first()?;
    if leg.from != origin {
        return None;
    }
    let dx = (i64::from(leg.to.x) - i64::from(origin.x)) as f32;
    let dy = (i64::from(leg.to.y) - i64::from(origin.y)) as f32;
    let facing = (dx != 0.0 || dy != 0.0).then(|| dx.atan2(dy));
    // A visible release may disclose only its origin, or a vertical path.
    // A neutral body cue acknowledges the event without inventing a heading.
    let (motion, launcher) = if facing.is_some() {
        motion(&ability.id, source.grips)
    } else {
        (Move::Projectile(ProjectileMotion::Brace), None)
    };
    Some(Release {
        actor: *caster,
        origin: Position {
            x: origin.x.checked_add(offset.x)?,
            y: origin.y.checked_add(offset.y)?,
            z: origin.z.checked_add(offset.z)?,
        },
        facing,
        motion,
        launcher,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_client_3d_model::{EffectSource, View};
    use tor_protocol::{ContentRef, EffectPresentation, EffectTiming};

    fn at(x: i32, y: i32, z: i32) -> Position {
        Position { x, y, z }
    }

    fn shot(caster: Option<ActorTarget>, id: &str, segments: Vec<Vec<Position>>) -> Happening {
        Happening::Effect {
            caster,
            source: None,
            ability: Some(ContentRef {
                id: id.into(),
                name: "display name is not a rule".into(),
            }),
            tick: 42,
            timing: EffectTiming::Instant,
            presentation: EffectPresentation::neutral(EffectAppearance::Missile),
            object_model: Some(ItemModel::Arrow),
            delivery: EffectDelivery::Projectile,
            cue: EffectCue::Physical,
            segments,
        }
    }

    fn plan(mut fact: Happening, view: &View, offset: IVec3) -> Option<Release> {
        if let Happening::Effect {
            caster,
            source,
            segments,
            ..
        } = &mut fact
        {
            *source = segments
                .first()
                .and_then(|segment| segment.first())
                .and_then(|origin| EffectSource::from_picture(*caster, *origin, &view.actors));
        }
        release_for(&fact, offset)
    }

    #[test]
    fn projectile_plan_freezes_visible_origin_grip_and_heading() {
        let mut view = crate::test_support::view(1);
        let mut actor = crate::test_support::actor(11);
        actor.wearing.weapons = [Some(ItemModel::Shortbow), None];
        let at0 = at(0, 0, 0);
        let mut upper = actor.clone();
        upper.position.z = 1;
        view.actors = vec![upper, actor.clone()];
        let fact = shot(
            Some(actor.id),
            "rogue.launch",
            vec![vec![at0, at(1, 0, 0), at(2, 1, 0)]],
        );
        let release = plan(fact, &view, IVec3::new(3, -2, 1)).unwrap();
        assert_eq!(release.origin, at(3, -2, 1));
        assert_eq!(
            release.motion,
            Move::Projectile(ProjectileMotion::Launch(
                GripSide::Right,
                ItemModel::Shortbow
            ))
        );
        assert!(release
            .facing
            .is_some_and(|facing| facing > 1.0 && facing <= std::f32::consts::FRAC_PI_2));
        assert!(release.still_matches(release.origin, &actor.wearing));
        assert!(!release.still_matches(at0, &actor.wearing));
        actor.wearing.weapons[0] = Some(ItemModel::Mace);
        assert!(!release.still_matches(release.origin, &actor.wearing));
    }

    #[test]
    fn projectile_plan_cannot_infer_an_origin_or_select_an_ambiguous_launcher() {
        let mut view = crate::test_support::view(1);
        let mut actor = crate::test_support::actor(11);
        actor.wearing.weapons = [Some(ItemModel::Shortbow), Some(ItemModel::Crossbow)];
        view.actors.push(actor.clone());
        let origin = at(0, 0, 0);
        let end = at(1, 0, 0);
        for fact in [
            shot(None, "rogue.launch", vec![vec![origin, end]]),
            shot(Some(actor.id), "custom.launch", vec![vec![origin, end]]),
            shot(Some(actor.id), "rogue.launch", vec![vec![end, at(2, 0, 0)]]),
        ] {
            assert!(plan(fact, &view, IVec3::ZERO).is_none());
        }
        let hidden_gap = shot(
            Some(actor.id),
            "rogue.launch",
            vec![vec![origin], vec![end, at(2, 0, 0)]],
        );
        let neutral = plan(hidden_gap, &view, IVec3::ZERO).unwrap();
        assert_eq!(neutral.motion, Move::Projectile(ProjectileMotion::Brace));
        assert_eq!(neutral.facing, None);
        let launch = shot(Some(actor.id), "rogue.launch", vec![vec![origin, end]]);
        assert_eq!(
            plan(launch.clone(), &view, IVec3::ZERO).unwrap().motion,
            Move::Projectile(ProjectileMotion::Brace)
        );
        view.actors[0].wearing.weapons = [None, Some(ItemModel::Crossbow)];
        assert_eq!(
            plan(launch.clone(), &view, IVec3::ZERO).unwrap().motion,
            Move::Projectile(ProjectileMotion::Launch(
                GripSide::Left,
                ItemModel::Crossbow
            ))
        );
        let toss = shot(Some(actor.id), "rogue.throw", vec![vec![origin, end]]);
        assert_eq!(
            plan(toss, &view, IVec3::ZERO).unwrap().motion,
            Move::Projectile(ProjectileMotion::Toss)
        );
    }

    #[test]
    fn projectile_ability_without_an_authorized_release_has_no_lead() {
        let event: Event = Happening::Ability {
            caster: None,
            target: None,
            id: "rogue.launch".into(),
            name: "Launch".into(),
            outcome: tor_protocol::AbilityOutcome::Miss,
            strike: None,
        }
        .into();
        assert_eq!(event.lead(), 0.0);
    }
}
