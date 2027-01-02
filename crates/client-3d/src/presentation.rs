//! Freeze local animation cues with the disclosed picture, before a later
//! observation changes the actor's location or equipment.
use crate::creatures::{GripSide, Move, ProjectileMotion};
use crate::{Happening, Position};
use bevy::prelude::IVec3;
pub(crate) use projectile_presentation::is_projectile_ability;
use tor_client_3d_model::{
    projectile_presentation::{self, ProjectileRelease, ReleaseMotion},
    Wearing,
};
use tor_protocol::ActorTarget;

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
    pub facing: Option<f32>,
    pub motion: Move,
    evidence: ProjectileRelease,
}

impl Release {
    pub fn lead(self) -> f32 {
        self.motion.duration() * self.motion.impact()
    }

    pub fn still_matches(self, cell: Position, wearing: &Wearing) -> bool {
        self.evidence.still_matches(cell, wearing)
    }
}

/// Translate disclosed, renderer-free release evidence into the local rig cue.
pub(crate) fn release_for(fact: &Happening, offset: IVec3) -> Option<Release> {
    let evidence = projectile_presentation::release_for(fact)?.translated(offset.to_array())?;
    let facing = evidence
        .direction
        .map(|[dx, dy]| (dx as f32).atan2(dy as f32));
    let motion = Move::Projectile(match evidence.motion {
        ReleaseMotion::Launcher { grip, item } => {
            ProjectileMotion::Launch(*GripSide::ALL.get(grip)?, item)
        }
        ReleaseMotion::Toss => ProjectileMotion::Toss,
        ReleaseMotion::Brace => ProjectileMotion::Brace,
    });
    Some(Release {
        actor: evidence.actor,
        facing,
        motion,
        evidence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_client_3d_model::{EffectSource, ItemModel, View};
    use tor_protocol::{
        ContentRef, EffectAppearance, EffectCue, EffectDelivery, EffectPresentation, EffectTiming,
    };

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
        assert_eq!(release.evidence.origin, at(3, -2, 1));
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
        assert!(release.still_matches(release.evidence.origin, &actor.wearing));
        assert!(!release.still_matches(at0, &actor.wearing));
        actor.wearing.weapons[0] = Some(ItemModel::Mace);
        assert!(!release.still_matches(release.evidence.origin, &actor.wearing));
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
