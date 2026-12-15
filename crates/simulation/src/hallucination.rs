//! Observer-only presentation after genuine acquisition. No identity, navigation,
//! targeting, condition lifetime or rules RNG authority is derived from samples.
use crate::appearance_catalog::{CreaturePresentation, ObjectPresentation};
use crate::appearance_state::{AppearanceChannel, AppearanceKey};
use crate::{ActorId, Game, GameError, Observation};
use std::collections::BTreeSet;
use tor_world::{Direction, Location, SightCell};

fn terrain_subject(at: Location) -> u64 {
    // Private deterministic location domain, including region and signed axes.
    [
        at.region.0,
        at.position.x as u32 as u64,
        at.position.y as u32 as u64,
        at.position.z as u32 as u64,
    ]
    .into_iter()
    .fold(0x7465727261696e31, |hash, word| {
        (hash ^ word).wrapping_mul(0x100000001b3)
    })
}
impl Game {
    fn presentation_key(
        &self,
        observer: ActorId,
        subject: u64,
        channel: AppearanceChannel,
        phase: u64,
    ) -> AppearanceKey {
        AppearanceKey {
            seed: self.seed,
            observer: observer.0,
            subject,
            channel,
            phase,
        }
    }
    /// Convert elapsed condition-active ticks to a private per-subject selector.
    /// Historical event fields already contain final selectors; never pass them here.
    pub(crate) fn hallucination_key(
        &self,
        observer: ActorId,
        subject: u64,
        channel: AppearanceChannel,
        clock: &crate::hallucination_clock::HallucinationCadence,
    ) -> AppearanceKey {
        let stream = self.presentation_key(observer, subject, channel, clock.generation());
        let phase = crate::appearance_state::hallucination_interval(stream, clock.elapsed_ticks());
        self.presentation_key(observer, subject, channel, phase)
    }
    fn hallucination_guise_key(
        &self,
        observer: ActorId,
        subject: ActorId,
        clock: &crate::hallucination_clock::HallucinationCadence,
    ) -> AppearanceKey {
        // A disguised actor still owns a creature timing stream. Item IDs live
        // in a separate namespace, even when their numeric values coincide.
        let mut key =
            self.hallucination_key(observer, subject.0, AppearanceChannel::Creature, clock);
        key.channel = AppearanceChannel::Item;
        key
    }
    pub(crate) fn cosmetic_object(
        &self,
        observer: ActorId,
        subject: u64,
        channel: AppearanceChannel,
        phase: u64,
    ) -> ObjectPresentation {
        self.content
            .presentation_catalog()
            .object(self.presentation_key(observer, subject, channel, phase))
    }
    pub(crate) fn hallucinated_actor_presentation(
        &self,
        observer: ActorId,
        subject: ActorId,
        sight: &[SightCell],
    ) -> Result<Option<CreaturePresentation>, GameError> {
        if observer == subject || !self.actor_visible_in_sight(observer, subject, sight) {
            return Ok(None);
        }
        let Some(clock) = self.projected_hallucination(observer)? else {
            return Ok(None);
        };
        Ok(Some(self.content.presentation_catalog().creature(
            self.hallucination_key(observer, subject.0, AppearanceChannel::Creature, &clock),
        )))
    }
    fn genuinely_sees_guise(
        &self,
        observer: ActorId,
        subject: ActorId,
        eyes: &BTreeSet<Location>,
    ) -> bool {
        let owner = &self.actors[&observer];
        let target = &self.actors[&subject];
        let senses = owner.perception();
        senses.sight
            && target.alive()
            && (!target.perception().invisible || senses.see_invisible)
            && self
                .body_cells(target.location, target.orientation, &target.body)
                .is_some_and(|body| body.iter().any(|(at, _)| eyes.contains(at)))
    }
    fn genuinely_known_stair(&self, observer: ActorId, at: Location) -> bool {
        self.explored_maps
            .get(&observer)
            .and_then(|map| map.cells.get(&at))
            .is_some_and(|appearance| {
                (appearance.stairs_up || appearance.stairs_down)
                    && appearance.object_presentation.is_none()
            })
    }
    pub(crate) fn apply_hallucinated_map_presentation(
        &self,
        observer: ActorId,
        view: &mut crate::MapObservation,
        sight: &[SightCell],
    ) -> Result<(), GameError> {
        let Some(clock) = self.projected_hallucination(observer)? else {
            return Ok(());
        };
        let eyes = sight.iter().map(|cell| cell.location).collect();
        self.apply_hallucinated_map_fields(
            observer,
            &clock,
            &eyes,
            &mut view.visible_cells,
            &mut view.ground_items,
            &view.exits,
        );
        Ok(())
    }

    fn apply_hallucinated_map_fields(
        &self,
        observer: ActorId,
        clock: &crate::hallucination_clock::HallucinationCadence,
        eyes: &BTreeSet<Location>,
        visible_cells: &mut tor_world::Shared<Vec<crate::CellView>>,
        ground_items: &mut [crate::GroundItemView],
        exits: &[crate::ExitView],
    ) {
        for item in ground_items {
            if !eyes.contains(&item.location) {
                continue;
            }
            item.presentation = Some(self.content.presentation_catalog().object(
                self.hallucination_key(observer, item.id.0, AppearanceChannel::Item, clock),
            ));
            item.identity = crate::ItemClass::Misc.unknown_identity();
            item.knowledge = crate::ItemKnowledge::default();
            item.name = "object".into();
            item.appearance = "object".into();
            item.description.clear();
            item.asset = None;
            item.corpse = None;
        }
        let disclosed_stairs: BTreeSet<_> = exits
            .iter()
            .filter(|exit| matches!(exit.direction, Direction::Up | Direction::Down))
            .map(|exit| exit.location)
            .collect();
        for cell in crate::observation::observation_cells_mut(visible_cells).iter_mut() {
            if eyes.contains(&cell.location)
                && !self.genuinely_known_stair(observer, cell.location)
                && !cell.wall
                && disclosed_stairs.contains(&cell.location)
            {
                cell.object_presentation = Some(self.content.presentation_catalog().object(
                    self.hallucination_key(
                        observer,
                        terrain_subject(cell.location),
                        AppearanceChannel::Terrain,
                        clock,
                    ),
                ));
            }
        }
    }

    pub(crate) fn apply_hallucinated_presentation(
        &self,
        view: &mut Observation,
        sight: &[SightCell],
    ) -> Result<(), GameError> {
        let observer = view.actor;
        let Some(clock) = self.projected_hallucination(observer)? else {
            return Ok(());
        };
        let eyes: BTreeSet<_> = sight.iter().map(|cell| cell.location).collect();
        for object in &mut view.apparent_objects {
            if !self.genuinely_sees_guise(observer, object.subject, &eyes) {
                continue;
            }
            object.presentation = Some(
                self.content
                    .presentation_catalog()
                    .object(self.hallucination_guise_key(observer, object.subject, &clock)),
            );
            object.appearance.name = "object".into();
            object.appearance.description.clear();
            object.appearance.asset = None;
        }
        for actor in &mut view.visible_actors {
            if let Some(presentation) =
                self.hallucinated_actor_presentation(observer, actor.id, sight)?
            {
                actor.name = presentation.name.to_string();
                actor.asset = presentation.asset.as_ref().map(ToString::to_string);
                // True body details would betray the false figure.
                actor.gender = None;
                actor.worn.clear();
                actor.presentation = Some(presentation);
            }
        }
        self.apply_hallucinated_map_fields(
            observer,
            &clock,
            &eyes,
            &mut view.visible_cells,
            &mut view.ground_items,
            &view.exits,
        );
        Ok(())
    }
}

#[cfg(test)]
#[path = "hallucination_view_tests.rs"]
pub(crate) mod tests;
