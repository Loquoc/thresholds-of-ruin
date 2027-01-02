//! Renderer-independent physical release evidence. A pictured launcher and
//! the first disclosed flight leg authorize a body cue; hidden fragments
//! still travel, but do not authorize an invented origin or held item.
use crate::{playback::straight_runs, Happening, ItemModel, Wearing};
use tor_protocol::{ActorTarget, EffectAppearance, EffectCue, EffectDelivery, Position};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseMotion {
    Launcher { grip: usize, item: ItemModel },
    Toss,
    Brace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectileRelease {
    pub actor: ActorTarget,
    pub origin: Position,
    /// Horizontal direction of the first disclosed straight leg, if any.
    pub direction: Option<[i64; 2]>,
    pub motion: ReleaseMotion,
}

impl ProjectileRelease {
    pub fn translated(mut self, offset: [i32; 3]) -> Option<Self> {
        self.origin = Position {
            x: self.origin.x.checked_add(offset[0])?,
            y: self.origin.y.checked_add(offset[1])?,
            z: self.origin.z.checked_add(offset[2])?,
        };
        Some(self)
    }

    pub fn still_matches(self, cell: Position, wearing: &Wearing) -> bool {
        cell == self.origin
            && match self.motion {
                ReleaseMotion::Launcher { grip, item } => wearing
                    .held_grips()
                    .get(grip)
                    .is_some_and(|held| held.is_some_and(|(model, _)| model == item)),
                _ => true,
            }
    }
}

pub fn is_projectile_ability(id: &str) -> bool {
    matches!(id, "rogue.launch" | "rogue.throw")
}

/// A recognized outcome is not necessarily an authorized source cue.
pub fn reported_projectile(fact: &Happening) -> bool {
    match fact {
        Happening::Effect {
            ability: Some(ability),
            delivery: EffectDelivery::Projectile,
            ..
        } => is_projectile_ability(&ability.id),
        Happening::Ability { id, .. } => is_projectile_ability(id),
        _ => false,
    }
}

pub fn release_for(fact: &Happening) -> Option<ProjectileRelease> {
    let Happening::Effect {
        caster: Some(actor),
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
    if origin != source.origin {
        return None;
    }
    let end = if first.len() == 1 {
        origin
    } else {
        let (start, end) = *straight_runs(first).first()?;
        if start != 0 {
            return None;
        }
        first[end]
    };
    let direction = [
        i64::from(end.x) - i64::from(origin.x),
        i64::from(end.y) - i64::from(origin.y),
    ];
    let direction = (direction != [0, 0]).then_some(direction);
    let motion = if direction.is_none() {
        ReleaseMotion::Brace
    } else if ability.id == "rogue.throw" {
        ReleaseMotion::Toss
    } else {
        let mut launchers = source.grips.iter().enumerate().filter_map(|(grip, item)| {
            item.filter(|model| matches!(model, ItemModel::Shortbow | ItemModel::Crossbow))
                .map(|item| (grip, item))
        });
        match launchers.next().filter(|_| launchers.next().is_none()) {
            Some((grip, item)) => ReleaseMotion::Launcher { grip, item },
            None => ReleaseMotion::Brace,
        }
    };
    Some(ProjectileRelease {
        actor: *actor,
        origin,
        direction,
        motion,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EffectSource;
    use tor_protocol::{ContentRef, EffectPresentation, EffectTiming};

    fn at(x: i32, y: i32, z: i32) -> Position {
        Position { x, y, z }
    }

    fn fact(id: &str, grips: [Option<ItemModel>; 2], segments: Vec<Vec<Position>>) -> Happening {
        Happening::Effect {
            caster: Some(ActorTarget::from_digest([1; 32])),
            ability: Some(ContentRef {
                id: id.into(),
                name: "not semantic".into(),
            }),
            source: Some(EffectSource {
                origin: at(0, 0, 0),
                grips,
            }),
            presentation: EffectPresentation::neutral(EffectAppearance::Missile),
            delivery: EffectDelivery::Projectile,
            cue: EffectCue::Physical,
            object_model: Some(ItemModel::Arrow),
            tick: 1,
            timing: EffectTiming::Instant,
            segments,
        }
    }

    #[test]
    fn source_and_first_leg_authorize_only_the_original_launcher() {
        let bow = Some(ItemModel::Shortbow);
        let mut wearing = Wearing {
            weapons: [bow, None],
            ..Default::default()
        };
        let event = fact(
            "rogue.launch",
            [bow, None],
            vec![vec![at(0, 0, 0), at(1, 0, 0), at(2, 1, 0)]],
        );
        let release = release_for(&event).unwrap();
        assert_eq!(release.direction, Some([2, 1]));
        assert_eq!(
            release.motion,
            ReleaseMotion::Launcher {
                grip: 0,
                item: ItemModel::Shortbow
            }
        );
        assert!(release.still_matches(at(0, 0, 0), &wearing));
        assert!(!release.still_matches(at(1, 0, 0), &wearing));
        wearing.weapons = [Some(ItemModel::Crossbow), None];
        assert!(!release.still_matches(at(0, 0, 0), &wearing));
        let shifted = release.translated([3, -2, 1]).unwrap();
        assert_eq!(shifted.origin, at(3, -2, 1));
        assert!(shifted.translated([i32::MAX, 0, 0]).is_none());
    }

    #[test]
    fn hidden_or_vertical_geometry_never_invents_a_heading_or_launcher() {
        let bow = Some(ItemModel::Shortbow);
        let hidden = fact(
            "rogue.launch",
            [bow, None],
            vec![vec![at(1, 0, 0), at(2, 0, 0)]],
        );
        assert!(reported_projectile(&hidden));
        assert!(release_for(&hidden).is_none());
        let point = fact(
            "rogue.launch",
            [bow, None],
            vec![vec![at(0, 0, 0)], vec![at(1, 0, 0), at(2, 0, 0)]],
        );
        let vertical = fact(
            "rogue.launch",
            [bow, None],
            vec![vec![at(0, 0, 0), at(0, 0, 1)]],
        );
        for event in [point, vertical] {
            let release = release_for(&event).unwrap();
            assert_eq!(
                (release.direction, release.motion),
                (None, ReleaseMotion::Brace)
            );
        }
        let path = vec![vec![at(0, 0, 0), at(1, 0, 0)]];
        let ambiguous = fact(
            "rogue.launch",
            [bow, Some(ItemModel::Crossbow)],
            path.clone(),
        );
        let toss = fact("rogue.throw", [bow, None], path);
        assert_eq!(
            release_for(&ambiguous).unwrap().motion,
            ReleaseMotion::Brace
        );
        assert_eq!(release_for(&toss).unwrap().motion, ReleaseMotion::Toss);
    }
}
