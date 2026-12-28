//! Thread-local operation counters, deliberately outside persisted game state.
//! They read no clock and never participate in simulation decisions.
use std::cell::Cell;

/// Clock-free opt-in host profiling notifications.
pub mod spans;

/// Declares every work counter once: its [`WorkCounts`] field, its live
/// per-thread cell and, when named, the function that increments it. `name()`
/// adds one; `name(amount)` adds `amount`. Counters without a function are
/// incremented by the combined functions after the list.
macro_rules! work_counters {
    (@amount) => {
        1
    };
    (@amount $amount:ident) => {
        $amount
    };
    ($($(#[$doc:meta])* $field:ident $(=> $increment:ident($($amount:ident)?))?,)*) => {
        #[derive(Clone, Copy, Debug, Default)]
        pub struct WorkCounts {
            $($(#[$doc])* pub $field: usize,)*
        }

        /// One cell per counter, so an increment touches only its own.
        struct Counters {
            $($field: Cell<usize>,)*
        }

        thread_local! {
            static COUNTERS: Counters = const { Counters { $($field: Cell::new(0),)* } };
        }

        impl Counters {
            fn snapshot(&self) -> WorkCounts {
                WorkCounts { $($field: self.$field.get(),)* }
            }
            #[cfg(any(test, debug_assertions))]
            fn restore(&self, counts: WorkCounts) {
                $(self.$field.set(counts.$field);)*
            }
        }

        $($(
            pub(crate) fn $increment($($amount: usize)?) {
                add(|c| &c.$field, work_counters!(@amount $($amount)?));
            }
        )?)*
    };
}

work_counters! {
    health_derivations => health_derivation(),
    /// Owned personal-stat expansions; frozen fact capture does not expand.
    own_stats_materializations,
    /// Elements cloned from permanent projected collections during expansion.
    own_stats_static_entries_copied,
    /// Permanent record compilations, including standalone build validation.
    permanent_creature_compiles => permanent_creature_compile(),
    /// Exact permanent-input equality calls; permitted only at build replacement.
    permanent_input_comparisons => permanent_input_comparison(),
    /// Effective folds from permanent inputs; no HD traversal is needed.
    dynamic_creature_folds => dynamic_creature_fold(),
    /// Raw HD records visited by compilation/counting/Health sampling.
    raw_hit_die_visits => raw_hit_die_visit(),
    /// Raw species catalog reads, permitted at permanent compilation and inspection.
    raw_species_lookups => raw_species_lookup(),
    advancement_choice_visits => advancement_choice_visit(),
    /// Individual exact Health entries copied, excluding shared Arc clones.
    health_provenance_copies => health_provenance_copy(),
    creature_build_copies => creature_build_copy(),

    /// Actor snapshots captured only while contextual recovery has watched owners.
    perception_witness_captures => perception_witness_capture(),
    /// Awareness observers settled without projecting their view: no
    /// engagement and no faction enemy present, so no contact is possible.
    awareness_observers_without_hostility => awareness_observers_without_hostility(),
    /// Awareness observers skipped because no change since the last
    /// reconciliation reaches their footprint.
    awareness_observers_unaffected => awareness_observers_unaffected(),
    /// Attack listeners skipped because neither the attacker's body nor the
    /// attack's sound reaches their footprint.
    attack_listeners_unaffected => attack_listeners_unaffected(),
    /// Attack listeners read but dismissed without scene work: they hear
    /// nothing and their footprint misses the attacker's body.
    attack_listeners_unheard => attack_listener_unheard(),
    /// Footsteps, doors and shouts that looked for listeners.
    sounds_emitted => sound_emitted(),
    /// AI actors those sounds' fields could reach, before hearing range.
    sound_listeners => sound_listener_candidates(listeners),
    /// Listeners that heard such a sound and heeded its kind.
    sounds_heeded => sound_heeded(),
    /// Actors whose map disclosure inputs were compared after a transition.
    map_disclosure_examinations => map_disclosure_examination(),
    /// Preparation owners whose visit was skipped because nothing their
    /// check reads changed since the previous pass left them waiting.
    preparation_owners_unaffected => preparation_owner_unaffected(),
    /// Scene cells compared to decide whether navigation must refresh.
    navigation_scene_cells_compared => navigation_scene_cells_compared(cells),
    /// Projection entries kept because the subject's visibility was unchanged.
    actor_disclosures_reused => actor_disclosure_reused(),
    descriptor_lookups => descriptor_lookup(),
    /// Full Game snapshots, separate from copy-on-write actor table copies.
    game_clones => game_clone(),
    /// Hook sites whose kind some binding subscribes to, so they ran a keyed
    /// lookup. Unsubscribed sites (every site of an unscripted game) cost one
    /// mask test and are deliberately not counted.
    hook_lookups => hook_lookup(),
    /// Facts matched by a binding or due timer.
    hook_facts_noted => hook_fact_noted(),
    /// Batched calls into the installed hook host.
    hook_handler_calls => hook_handler_called(),
    /// Plane shifts attempted (voluntary, forced or scripted), including
    /// blocked ones. A single-plane game records none.
    plane_shifts => plane_shift(),
    /// Movement-mode checks rolled for plane-granted movement.
    plane_glide_checks => plane_glide_check(),
    /// Regions added to a residency set because an overlap partner was in it.
    plane_coactivated_regions => plane_coactivated(regions),
    /// Echo cells produced by cross-plane perception channels.
    plane_channel_cells => plane_channel_cells(cells),
    /// Loaded actors scanned while collecting cross-plane channel actor echoes.
    plane_channel_actor_scans => plane_channel_actor_scan(),
    /// Empty unlinked region records constructed on the fast empty-slice path.
    plane_empty_shadow_builds => plane_empty_shadow_build(),
    /// Actual equipment-candidate projections, including eligibility and ranking.
    gear_projections => gear_projection(),
    /// Actors enumerated by the preparation scheduler, including idle actors.
    preparation_candidates => preparation_candidates(count),
    /// Non-frozen pending owners reached by the ordered resolver, once per outer pass.
    preparation_owner_visits => preparation_owner_visit(),
    /// Availability evaluations actually invoked by ordered preparation resolution.
    /// AI/menu availability probes are intentionally excluded from this phase counter.
    preparation_validation_evaluations => preparation_validation_evaluation(),
    /// Actual availability evaluations by lifecycle state, not snapshot estimates.
    preparation_validations_due,
    preparation_validations_not_due,
    preparation_validations_paused,
    /// Ordered availability results reused under a complete matching witness.
    preparation_validation_reuses => preparation_validation_reuse(),
    /// Borrowed retry decisions, and actual strong-shared no-op detachments avoided.
    growth_retry_decisions,
    growth_retry_required,
    growth_retry_shared_noops,
    /// Requests inside one immutable validation, including reused owner facts.
    preparation_owner_projection_requests => preparation_owner_projection_request(),
    /// Actual owner queries; includes absent owners, separately from owned projections.
    preparation_owner_projections,
    preparation_owner_owned_projections,
    /// Compact distinct subjects staged by awareness, not body-reference rows.
    awareness_subject_candidates => awareness_subject_candidates(count),
    /// Derived proof work, separate from logical scheduler/observer coverage.
    preparation_residency_proof_hits => preparation_residency_proof_hit(),
    streaming_actor_region_queries => streaming_actor_region_query(),
    region_contribution_actor_rebuilds => region_contribution_actor_rebuild(),
    region_contribution_item_rebuilds => region_contribution_item_rebuild(),
    region_contribution_bucket_visits => region_contribution_bucket_visit(),
    region_contribution_cold_refreshes => region_contribution_cold_refresh(),
    scheduler_scans => scheduler_scan(),
    scheduler_reuses => scheduler_reuse(),
    /// Linked-region sets computed for a world allocation, before the prepare policy.
    linked_region_builds => linked_region_build(),
    mutation_publications => mutation_publication(),
    mutation_frames => mutation_frame(),
    mutation_frame_unknowns => mutation_frame_unknown(),
    /// Active preparation residency computations, excluding the no-pending/paused fast path.
    /// Includes all ensure_preparation_residency callers, not only ordered resolution.
    preparation_residency_evaluations => preparation_residency_evaluation(),
    /// Owned pending-plan snapshots taken by the ordered resolver.
    preparation_snapshots => preparation_snapshot(),
    strike_resolutions => strike_resolution(),
    rider_resolutions => rider_resolution(),
    observations => observation(),
    /// Reference-only row vectors materialized, excluding direct event lookups.
    actor_reference_vectors,
    actor_reference_rows,
    /// Complete raw World-fact projections built, including empty scenes; excludes cache hits.
    raw_world_fact_builds,
    /// Distinct (location, frame) occurrences visited by those raw World-fact builds.
    raw_world_fact_cells,
    /// Sound fields flooded, for attacks and other sounds.
    sound_fields,
    /// Cells those sound fields reached.
    sound_field_cells,
    /// Actor payloads cloned by table mutation or owned removal/replacement.
    /// Historical field name; this is not the number of whole-table detaches.
    actor_table_copies => actor_table_copy(count),
    /// Ordered table entries (shared handles) copied by outer COW detachment.
    /// Separate from payload clones: table detachment still costs O(actor count).
    actor_table_entries_copied => actor_table_entries_copy(count),
    physics_steps => physics_step(),
    body_cells => body_cells(count),
    /// Horizontal neighborhood directions examined for ground-scare reconciliation.
    control_contact_neighbor_probes => control_contact_neighbor_probe(),
    scenes => scene(),
    /// Disclosed-location membership requests, independent of physical contact.
    scene_membership_lookups => scene_membership_lookup(),
    /// Sight cells visited by membership scans or index construction.
    scene_membership_cells => scene_membership_cells(count),
    /// Sight cells copied into or out of the derived scene cache.
    scene_cells_copied => scene_cells_copied(count),
    /// CellView rows copied while producing ordinary or decision observations.
    /// Excludes independent consumer snapshot clones and protocol conversion.
    observation_cells_copied => observation_cells_copied(count),
    item_candidates,
    item_ground_probes => item_ground_probe(),
    /// Rows checked for live fuel eligibility by expiry and burn passes.
    portable_fuel_candidates => portable_fuel_candidate(),
    actor_candidates => actor_candidates(count),
    /// Full observer-specific entity projection passes.
    perception_projections => perception_projection(),
    /// Location indexes built for observation/entity projection, excluding event proofs
    /// and the independent lazy scene-membership cache. Includes empty indexes.
    projection_location_indexes,
    /// Input sight-cell occurrences visited while constructing those indexes.
    projection_location_cells,
    /// Individual body classifications, including bounded single-target checks.
    actor_disclosures => actor_disclosure(),
    /// Lazy observer contact neighborhoods, independent of concealed target count.
    contact_neighborhoods => contact_neighborhood(),
    /// Retained contact neighborhoods reused after unrelated visibility
    /// changes, because the source and the bodies beside it are unchanged.
    contact_neighborhood_reuses => contact_neighborhood_reuse(),
    /// Bounded physical contact endpoint probes (at most 26 per source body cell).
    contact_route_probes => contact_route_probe(),
    /// Historical compact bindings actually inspected for committed disclosure.
    event_receipt_binding_inspections => event_receipt_binding_inspections(count),
    /// Compact binding entries copied because a shared receipt batch diverged.
    event_receipt_cow_bindings => event_receipt_cow_bindings(count),
    route_searches => route_search(),
    stack_candidates => stack_candidate(),
    knowledge_checks,
    timer_candidates => timer_candidate(),
    cooldown_deadline_candidates => cooldown_deadline_candidates(count),
    cooldown_entries_advanced => cooldown_entries_advanced(count),
    cooldown_entries_copied => cooldown_entries_copied(count),
    ability_plans => ability_plan(),
    decision_scenes => decision_scene(),
    ordinary_scenes => ordinary_scene(),
    ai_precommit_ordinary_scenes => ai_precommit_ordinary_scenes(count),
    /// Supported defensive candidates visited in authored-priority order.
    ai_defense_candidates => ai_defense_candidate(),
    /// Whole own-source folds for one immutable defensive comparison baseline.
    ai_defense_source_scans => ai_defense_source_scan(),
    /// Visit entries copied when an idle decision changes its shared region bucket.
    ai_visit_entries_copied => ai_visit_entries_copied(count),

    /// Committed autonomous decisions. These behavior counts describe what
    /// creatures did, for arena reports and benches; no decision reads them.
    ai_decisions,
    /// Decisions in the Attack state: a licensed threat and not frightened.
    ai_attack_decisions,
    /// Attack-state decisions that used an ability, such as a strike.
    ai_attack_abilities,
    /// Attack-state decisions that moved.
    ai_attack_moves,
    /// Attack-state decisions that waited, including blocked ones.
    ai_attack_waits,
    /// Waits because another creature blocked the pursuit and no detour was found.
    ai_blocked_waits,
    /// Decisions in the Flee state.
    ai_flee_decisions,
    /// Flee-state decisions that moved.
    ai_flee_moves,
    /// Decisions that left the Flee state: the threat was lost or fear ended.
    ai_escapes,
    /// Decisions that started an engagement where none was live.
    ai_engagements_started,
    /// Pursuit steps toward a free side of the target that the pursuer's
    /// allies left to it, instead of toward the target itself.
    ai_side_approaches,
    /// Decisions that held back because allies had every side of the target:
    /// a step out of a doorway or corridor, or a wait.
    ai_hold_backs,
    /// Sidesteps that clear a ray's line past a disclosed ally.
    ai_line_sidesteps,
    /// Retreat steps that a visible ally decided among equally good ones.
    ai_ally_retreats,
    /// Doors a fleeing creature closed behind it.
    ai_doors_closed,
    /// Decisions that held, or stepped into, a narrow passage while outnumbered.
    ai_choke_holds,
    /// Decisions that waited beside a door, or stepped toward one, on an alert.
    ai_ambush_waits,
    /// Steps back from an approaching target that keep it in range.
    ai_kite_steps,
    /// Melee attacks the combat lookahead preferred to stepping out for a
    /// ranged attack.
    ai_lookahead_holds,
    /// Steps toward a target the combat lookahead preferred to attacking
    /// from range.
    ai_lookahead_closes,
    /// Gold a greedy creature left at its hoard.
    ai_hoard_drops,
    /// Decisions that moved an engagement from one foe to another.
    ai_target_changes,
    /// Flee decisions that only morale caused, not the authored threshold.
    ai_morale_flights,
    /// Allies seen dying, counted once per witness.
    ai_deaths_witnessed => ai_death_witnessed(),
    /// Foes newly remembered as dangerous.
    ai_dangerous_foes => ai_dangerous_foe(),
}

/// Which group tactic chose a committed decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tactic {
    SideApproach,
    HoldBack,
    LineSidestep,
    AllyRetreat,
    DoorClose,
    ChokeHold,
    Ambush,
    KeepDistance,
    MeleeHold,
    CloseIn,
    HoardDrop,
}

fn add(counter: impl FnOnce(&Counters) -> &Cell<usize>, amount: usize) {
    COUNTERS.with(|counters| {
        let cell = counter(counters);
        cell.set(cell.get() + amount);
    });
}

pub fn work_counts() -> WorkCounts {
    COUNTERS.with(Counters::snapshot)
}

/// Run test or debug-only verification without letting its work show in the
/// counts that production contracts pin.
#[cfg(any(test, debug_assertions))]
pub(crate) fn uncounted<T>(verify: impl FnOnce() -> T) -> T {
    let saved = work_counts();
    let result = verify();
    COUNTERS.with(|counters| counters.restore(saved));
    result
}

/// One committed autonomous decision, classified for the behavior counts.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AiCommitted {
    pub attack: bool,
    pub flee: bool,
    pub ability: bool,
    pub moved: bool,
    pub waited: bool,
    pub blocked: bool,
    pub escaped: bool,
    pub engagement_started: bool,
    pub target_changed: bool,
    pub morale_flight: bool,
    pub tactic: Option<Tactic>,
}

pub(crate) fn ai_committed(decision: AiCommitted) {
    let AiCommitted {
        attack,
        flee,
        ability,
        moved,
        waited,
        blocked,
        escaped,
        engagement_started,
        target_changed,
        morale_flight,
        tactic,
    } = decision;
    add(|c| &c.ai_decisions, 1);
    add(|c| &c.ai_attack_decisions, usize::from(attack));
    add(|c| &c.ai_attack_abilities, usize::from(attack && ability));
    add(|c| &c.ai_attack_moves, usize::from(attack && moved));
    add(|c| &c.ai_attack_waits, usize::from(attack && waited));
    add(|c| &c.ai_blocked_waits, usize::from(blocked && waited));
    add(|c| &c.ai_flee_decisions, usize::from(flee));
    add(|c| &c.ai_flee_moves, usize::from(flee && moved));
    add(|c| &c.ai_escapes, usize::from(escaped));
    add(
        |c| &c.ai_engagements_started,
        usize::from(engagement_started),
    );
    match tactic {
        None => {}
        Some(Tactic::SideApproach) => add(|c| &c.ai_side_approaches, 1),
        Some(Tactic::HoldBack) => add(|c| &c.ai_hold_backs, 1),
        Some(Tactic::LineSidestep) => add(|c| &c.ai_line_sidesteps, 1),
        Some(Tactic::AllyRetreat) => add(|c| &c.ai_ally_retreats, 1),
        Some(Tactic::DoorClose) => add(|c| &c.ai_doors_closed, 1),
        Some(Tactic::ChokeHold) => add(|c| &c.ai_choke_holds, 1),
        Some(Tactic::Ambush) => add(|c| &c.ai_ambush_waits, 1),
        Some(Tactic::KeepDistance) => add(|c| &c.ai_kite_steps, 1),
        Some(Tactic::MeleeHold) => add(|c| &c.ai_lookahead_holds, 1),
        Some(Tactic::CloseIn) => add(|c| &c.ai_lookahead_closes, 1),
        Some(Tactic::HoardDrop) => add(|c| &c.ai_hoard_drops, 1),
    }
    add(|c| &c.ai_target_changes, usize::from(target_changed));
    add(|c| &c.ai_morale_flights, usize::from(morale_flight));
}

pub(crate) fn item_view(concealed: bool) {
    add(|c| &c.item_candidates, 1);
    add(|c| &c.knowledge_checks, usize::from(concealed));
}

pub(crate) fn projection_location_index(cells: usize) {
    add(|c| &c.projection_location_indexes, 1);
    add(|c| &c.projection_location_cells, cells);
}

pub(crate) fn sound_field(cells: usize) {
    add(|c| &c.sound_fields, 1);
    add(|c| &c.sound_field_cells, cells);
}

pub(crate) fn raw_world_facts(cells: usize) {
    add(|c| &c.raw_world_fact_builds, 1);
    add(|c| &c.raw_world_fact_cells, cells);
}

/// Diagnostic copies of selected permanent own-stat collection elements only.
pub(crate) fn own_stats_materialization(entries: usize) {
    add(|c| &c.own_stats_materializations, 1);
    add(|c| &c.own_stats_static_entries_copied, entries);
}

/// Count the actual intermediate row container, not perception classification.
pub(crate) fn actor_reference_vector(rows: usize) {
    add(|c| &c.actor_reference_vectors, 1);
    add(|c| &c.actor_reference_rows, rows);
}

pub(crate) fn preparation_owner_projection(owned: bool) {
    add(|c| &c.preparation_owner_projections, 1);
    add(
        |c| &c.preparation_owner_owned_projections,
        usize::from(owned),
    );
}

pub(crate) fn preparation_validation_kind(active: bool, due: bool) {
    add(
        |c| match (active, due) {
            (false, _) => &c.preparation_validations_paused,
            (true, true) => &c.preparation_validations_due,
            (true, false) => &c.preparation_validations_not_due,
        },
        1,
    );
}

pub(crate) fn growth_retry_decision(required: bool, shared: bool) {
    add(|c| &c.growth_retry_decisions, 1);
    add(|c| &c.growth_retry_required, usize::from(required));
    add(
        |c| &c.growth_retry_shared_noops,
        usize::from(!required && shared),
    );
}

/// Offline aggregate of currently loaded finite-item authority. Never disclosed
/// through a player observation and never consulted by simulation decisions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FiniteClaimProfile {
    pub item_holds: usize,
    pub preparation_refs: usize,
    pub claimant_actors: usize,
    pub max_holds_per_item: usize,
    pub held_units: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_increment_adds_to_its_own_counter_only() {
        let before = work_counts();
        route_search();
        body_cells(3);
        hook_lookup();
        plane_coactivated(2);
        growth_retry_decision(false, true);
        let after = work_counts();
        assert_eq!(after.route_searches - before.route_searches, 1);
        assert_eq!(after.body_cells - before.body_cells, 3);
        assert_eq!(after.hook_lookups - before.hook_lookups, 1);
        assert_eq!(
            after.plane_coactivated_regions - before.plane_coactivated_regions,
            2
        );
        assert_eq!(
            after.growth_retry_decisions - before.growth_retry_decisions,
            1
        );
        assert_eq!(after.growth_retry_required, before.growth_retry_required);
        assert_eq!(
            after.growth_retry_shared_noops - before.growth_retry_shared_noops,
            1
        );
        assert_eq!(
            after.scenes, before.scenes,
            "an unrelated counter is untouched"
        );
    }

    #[test]
    fn verification_work_never_shows_in_any_counter() {
        let before = work_counts();
        let result = uncounted(|| {
            scene();
            hook_handler_called();
            plane_shift();
            preparation_validation_kind(true, false);
            7
        });
        assert_eq!(result, 7);
        let after = work_counts();
        assert_eq!(after.scenes, before.scenes);
        assert_eq!(after.hook_handler_calls, before.hook_handler_calls);
        assert_eq!(after.plane_shifts, before.plane_shifts);
        assert_eq!(
            after.preparation_validations_not_due,
            before.preparation_validations_not_due
        );
    }
}
