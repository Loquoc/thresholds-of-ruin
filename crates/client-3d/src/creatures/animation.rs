use super::anatomy::{BirdBody, FOOT_SCALE, HIP_SCALE};
use super::geometry::{floater_mote, wisp_flame_pose, FLOATER_HOVER};
use super::geometry::{
    snake_fang_rotation, snake_ground_height, snake_link, SnakeLivePath, BIRD_ANKLE, SNAKE,
    SNAKE_WARNING_LIFT,
};
use super::hair_contact::ContactDetail;
use super::*;

mod antic_frame;
pub(super) use antic_frame::AnticFrame;
mod carriage;
mod curves;
mod foot_trajectory;
pub use carriage::WalkingCarriage;
pub(super) use curves::ease;
use curves::{envelope, stepped};
use foot_trajectory::beast_step;
mod death;
mod macarena;
pub use death::DeathMotion;
pub(super) mod publication;
mod rogue;
mod stance;
pub(super) mod transition;

// ---------------------------------------------------------------------------
// Posing.

mod dungeon_motion;
mod fall_contact;
mod pendant;
mod salamander;
fn fwd(a: f32) -> Quat {
    Quat::from_rotation_x(-a)
}

/// Tip a joint that points up or ahead (a torso, a head, a neck, a beast's
/// body) forward and down by `a`; negative rears it back. `fwd` is the same
/// motion for limbs, which hang down from their joints.
fn bow(a: f32) -> Quat {
    Quat::from_rotation_x(a)
}

/// Fit a hand target in the torso frame using the actual two-bone lengths.
/// The elbow hint selects the plane of the bend; the palm orientation is
/// independent of the arm's reach. Blend over the incoming pose.
fn reach_hand(
    p: &mut Pose,
    rig: &Rig,
    side: GripSide,
    wrist: Vec3,
    elbow_hint: Vec3,
    hand: Quat,
    weight: f32,
) {
    let [arm_joint, fore_joint, hand_joint] = side.arm_chain();
    let upper = rig.rest[fore_joint as usize];
    let lower = rig.rest[hand_joint as usize];
    let shoulder = rig.rest[arm_joint as usize] + p.off[arm_joint as usize];
    let reach = wrist - shoulder;
    let a = upper.length();
    let b = lower.length();
    if a.min(b) <= 0.001 || reach.length_squared() <= 1e-8 {
        return;
    }
    let axis = reach.normalize();
    let distance = reach.length().clamp((a - b).abs() + 0.001, a + b - 0.001);
    let along = (a * a - b * b + distance * distance) / (2.0 * distance);
    let bend = elbow_hint - axis * elbow_hint.dot(axis);
    if bend.length_squared() <= 1e-8 {
        return;
    }
    let elbow = axis * along + bend.normalize() * (a * a - along * along).max(0.0).sqrt();
    let arm = Quat::from_rotation_arc(upper.normalize(), elbow.normalize());
    let fore = arm.inverse()
        * Quat::from_rotation_arc(lower.normalize(), (axis * distance - elbow).normalize());
    for (joint, target) in [
        (arm_joint, arm),
        (fore_joint, fore),
        (hand_joint, (arm * fore).inverse() * hand),
    ] {
        p.rot[joint as usize] = p.rot[joint as usize].slerp(target, weight);
    }
}

/// Rotations and offsets for one frame, keyed by joint.
struct Pose {
    rot: [Quat; JOINTS],
    off: [Vec3; JOINTS],
    /// Fraction of each hand already occupied by a resting gesture this frame.
    /// Action and contact solves are independent of this idle-only budget.
    idle_hand_claim: [f32; 2],
    /// An active lower-body solve owns the posed legs even without travel.
    /// Fitted clothing must follow those already-interpolated landmarks.
    posed_leg_support: bool,
    /// An authored death handoff owns its complete contact choreography.
    /// The generic interpolator is a fallback, never a second handoff.
    death_entry_authored: bool,
}

impl Pose {
    fn new() -> Self {
        Self {
            rot: [Quat::IDENTITY; JOINTS],
            off: [Vec3::ZERO; JOINTS],
            idle_hand_claim: [0.; 2],
            posed_leg_support: false,
            death_entry_authored: false,
        }
    }

    /// A gesture may move the legs without going through a locomotion or
    /// action solve. Keep its already-eased contact for fitted clothing, but
    /// leave an upper-body-only gesture on the ordinary idle/travel blend.
    fn with_gesture_leg_support(&mut self, rig: &Rig, apply: impl FnOnce(&mut Self)) {
        if self.posed_leg_support || rig.plan != Plan::Biped || rig.hip_garments.is_empty() {
            apply(self);
            return;
        }
        let legs = |p: &Self| {
            BIPED_LEGS.map(|(leg, shin, foot)| {
                [leg, shin, foot].map(|j| (p.rot[j as usize], p.off[j as usize]))
            })
        };
        let before = legs(self);
        apply(self);
        self.posed_leg_support = legs(self) != before;
    }
    fn claim_idle_hand(&mut self, side: GripSide, weight: f32) {
        let claim = &mut self.idle_hand_claim[side.index()];
        *claim = claim.max(weight.clamp(0., 1.));
    }
    fn unclaimed_idle(&self, side: GripSide, weight: f32) -> f32 {
        weight * (1. - self.idle_hand_claim[side.index()])
    }
    fn r(&mut self, j: J, q: Quat) {
        self.rot[j as usize] *= q;
    }
    fn o(&mut self, j: J, v: Vec3) {
        self.off[j as usize] += v;
    }
}

/// When cloaks are fitted against their wearers. Without this resource, or with
/// an interval of zero, every cloak is fitted every frame. Otherwise one wearer
/// is fitted every `interval` frames, each taking its turn, so the cost of a
/// frame does not grow with the crowd; between fits a cloak keeps its last
/// fitted shape on its wearer.
#[derive(Resource, Debug, Default)]
pub(crate) struct CloakPacing {
    interval: u32,
    frame: u32,
    /// Cloak wearers posed in the previous frame.
    wearers: u32,
}

impl CloakPacing {
    pub(crate) fn every(interval: u32) -> Self {
        Self {
            interval,
            ..default()
        }
    }

    /// Whether the cloak wearer posed `ordinal`-th this frame is fitted now.
    fn fits(&self, ordinal: u32) -> bool {
        let wearers = self.wearers.max(1);
        self.interval == 0
            || (self.frame.is_multiple_of(self.interval)
                // Match one ordinal, not its residue: newly added wearers must not
                // repeat slots from the previous frame's smaller population.
                && (self.frame / self.interval) % wearers == ordinal)
    }

    fn finish_frame(&mut self, wearers: u32) {
        self.frame = self.frame.wrapping_add(1);
        self.wearers = wearers;
    }
}

/// Opt-in CPU attribution for the latest animation step; no history is retained.
/// Phases are pose/joints, robe fitting, drapes/segments, and hair/contact fitting.
#[derive(Resource, Default, Debug, PartialEq)]
pub(crate) struct MotionProfile {
    pub rigs: usize,
    pub hip_wearers: usize,
    pub hip_fits: usize,
    pub hip_reuses: usize,
    pub hip_bound_reuses: usize,
    pub cloak_wearers: usize,
    pub hair_chain_solves: u64,
    pub hair_distant_solves: u64,
    pub hair_wearer_frames: u64,
    pub hair_contact_frames: u64,
    pub hair_idle_deferrals: u64,
    pub hair_mesh_reuses: u64,
    pub cloak_fits: usize,
    pub cloak_reuses: usize,
    pub skinned_cloaks: usize,
    pub phases: [std::time::Duration; 4],
    pub hair_phases: [std::time::Duration; 4],
}

fn record_phase(
    profile: &mut Option<&mut MotionProfile>,
    phase: usize,
    started: Option<std::time::Instant>,
) {
    if let (Some(profile), Some(started)) = (profile.as_deref_mut(), started) {
        profile.phases[phase] += started.elapsed();
    }
}

/// Where hair solves run, and the camera that orders them.
#[derive(bevy::ecs::system::SystemParam)]
pub struct HairScheduling<'w, 's> {
    camera: Query<
        'w,
        's,
        (&'static Camera, &'static GlobalTransform),
        crate::portrait::ExplorationCamera,
    >,
    solving: Option<Res<'w, super::hair_budget::HairSolving>>,
    cloaks: Option<ResMut<'w, CloakPacing>>,
    render: Option<Res<'w, crate::render_profile::RenderProfile>>,
    idle_slot: Local<'s, u32>,
    portrait: Option<Res<'w, crate::portrait::Portrait>>,
}

/// A distant resting figure barely stirs. Stagger the costly mesh fit while
/// the joint swing and pose continue every frame. Bound the wait even if
/// adding or removing wearers changes the scheduling order.
fn fit_idle_layer(
    history: &mut Option<(u8, f32)>,
    eligible: bool,
    slot: bool,
    elapsed: f32,
) -> bool {
    if !eligible {
        *history = None;
        return true;
    }
    if let Some((skips, wait)) = *history {
        if !slot && skips < 2 && wait + elapsed < 0.1 {
            *history = Some((skips + 1, wait + elapsed));
            return false;
        }
    }
    *history = Some((0, 0.0));
    true
}

/// Reserve one place for motion and proximity and the other for the longest
/// wait among the remaining wearers. Displacing the current winner puts it
/// back in contention for the second place. One pass, no per-frame allocation.
#[derive(Default)]
struct CloakSlots {
    priority: Option<(u64, u32, Entity)>,
    oldest: Option<(u32, Entity)>,
}

impl CloakSlots {
    fn offer(&mut self, entity: Entity, age: u32, weight: u32) {
        let score = (u64::from(age) + 1) * u64::from(weight);
        let candidate = (score, age, entity);
        let other = if self.priority.is_none_or(|best| candidate > best) {
            self.priority.replace(candidate)
        } else {
            Some(candidate)
        };
        if let Some((_, wait, id)) = other {
            self.oldest = self.oldest.max(Some((wait, id)));
        }
    }

    fn fits(&self, entity: Entity, player: bool) -> bool {
        player
            || self.priority.is_some_and(|(_, _, id)| id == entity)
            || self.oldest.is_some_and(|(_, id)| id == entity)
    }
}

fn cloak_weight(anim: &Anim, at: Vec3, near: bool) -> u32 {
    let reacting = anim.action.is_some()
        || anim.hurt.is_some()
        || anim.dodge.is_some()
        || anim.dead.is_some_and(|progress| progress < 1.0)
        || (anim.dead.is_none() && anim.fallen > 0.0);
    let moving = anim.speed > 0.01
        || at.distance_squared(anim.last) > 1e-6
        || anim
            .target_yaw
            .is_some_and(|yaw| (yaw - anim.yaw).cos() < 0.999);
    1 + 3 * u32::from(near) + 3 * u32::from(moving) + 7 * u32::from(reacting)
}

type AnimatedRig<'a> = (
    Entity,
    &'a mut Rig,
    &'a mut Anim,
    &'a Transform,
    Option<&'a crate::ActorBody>,
    Has<Parked>,
);

#[derive(bevy::ecs::system::SystemParam)]
pub struct AnimationClock<'w> {
    time: Res<'w, Time>,
    pace: Option<Res<'w, crate::playback::Pace>>,
    bored: Option<Res<'w, Boredom>>,
}

/// Observe props at their actual animated sockets in live and studio rigs.
#[derive(bevy::ecs::system::SystemParam)]
pub struct HeldSockets<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    held: Query<'w, 's, &'static crate::scene::HeldItemProp>,
}

impl HeldSockets<'_, '_> {
    fn sample(&self, rig: &Rig, anim: &mut Anim) {
        use tor_client_3d_model::ItemModel;
        let items = GripSide::ALL.map(|side| {
            rig.joint(side.joint())
                .and_then(|hand| self.children.get(hand).ok())
                .and_then(|children| {
                    children
                        .iter()
                        .find_map(|child| self.held.get(child).ok().map(|item| item.0))
                })
        });
        anim.held_props = items.map(|item| item.is_some());
        anim.signature_grips = items.map(|item| {
            matches!(
                (rig.model, item),
                (CreatureModel::HornedReaper, Some(ItemModel::Scythe))
                    | (CreatureModel::DarkAngel, Some(ItemModel::LongSword))
                    | (
                        CreatureModel::Drider | CreatureModel::Centaur,
                        Some(ItemModel::Spear | ItemModel::Staff)
                    )
            )
        });
    }
}

/// Advance all timers, but only pose creatures in the current presentation.
pub fn animate(
    clock: AnimationClock,
    mut profile: Option<ResMut<MotionProfile>>,
    held: HeldSockets,
    mut rigs: Query<AnimatedRig<'_>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut joints: Query<&mut Transform, Without<Rig>>,
    mut scheduling: HairScheduling,
) {
    let background = scheduling
        .solving
        .is_some_and(|s| *s == super::hair_budget::HairSolving::Background);
    if let Some(profile) = profile.as_deref_mut() {
        *profile = MotionProfile::default();
    }
    // Authored poses and effects share elapsed presentation time. A slow frame
    // must not let a projectile land before the matching hurt or death pose.
    let elapsed = crate::playback::Pace::of(clock.pace, clock.time.delta_secs());
    // A held presentation frame must retain contact history and cloth transforms,
    // not re-evaluate the pose with a zero step.
    if elapsed <= 0.0 {
        return;
    }
    // Only numerical smoothing and the contact/cloth solve need a bounded step.
    let dt = elapsed.min(0.05);

    // Left alone for a minute, everyone starts to amuse themselves.
    let fun = clock.bored.map_or(0.0, |b| ease((b.0 - BORED_AFTER) / 3.0));
    let view = scheduling.camera.iter().next();
    let eye = view.map(|(_, transform)| transform.translation());
    let projection = view
        .filter(|_| scheduling.render.as_deref().is_some_and(|p| p.lod))
        .and_then(detail::ScreenScale::new);
    // Wearers whose hair awaits a contact solve, with their head frames and
    // distance from the camera; solved together once every pose is set.
    let mut wearers = Vec::new();
    let mut cloaked = 0;
    let mut hip_ordinal = 0;
    let portrait = scheduling.portrait.as_deref().and_then(|p| p.owner);
    use crate::render_profile::CloakPolicy;
    let policy = scheduling.render.as_deref().map(|p| p.cloaks);
    let mut slots = CloakSlots::default();
    if policy == Some(CloakPolicy::Priority) {
        for (entity, rig, anim, root, body, parked) in &rigs {
            if parked || rig.cloaks.is_empty() || body.is_some_and(|b| b.own) {
                continue;
            }
            let near = body.zip(eye).is_some_and(|(b, eye)| {
                eye.distance_squared(root.translation) <= (6.0 * b.height.max(1.0)).powi(2)
            });
            slots.offer(
                entity,
                anim.cloak_skips,
                cloak_weight(anim, root.translation, near),
            );
        }
    }
    let slot = *scheduling.idle_slot;
    *scheduling.idle_slot = (slot + 1) % 3;
    let mut parked_jobs = 0;
    for (entity, mut rig, mut anim, root, body, parked) in &mut rigs {
        // Actor roots are unparented. Their current Transform already includes
        // this Update's interpolation; GlobalTransform still describes last frame.
        let at = root.translation;
        let first = anim.time == 0.0;
        let last = anim.last;
        let delta = at - last;
        let moved = delta.with_y(0.0);
        let distance = moved.length();
        anim.last = at;
        // An abrupt displacement clears footing (or ghost cloth input),
        // unless both samples belong to the same continuous timed walk.
        let ghost = rig.style.trailing_ghost();
        let large_step = distance > 0.5 || (ghost && delta.y.abs() > 0.5);
        let placed = first
            || (large_step && !body.is_some_and(|body| body.walk.continues_between(last, at)));
        if placed {
            anim.transition = Default::default();
            if let Some(veil) = &mut rig.veil {
                veil.reset_motion();
            }
        }
        let step = if placed || anim.dead.is_some() {
            0.0
        } else {
            distance
        };
        // The displacement spans the whole frame, even when the contact
        // solver bounds its own step. Facing and footing share one threshold.
        let travel_speed = step / elapsed.max(1e-4) / rig.scale.max(0.2);
        let target_speed = (travel_speed / 4.0).min(1.0);
        let previous_speed = anim.speed;
        anim.speed += (target_speed - anim.speed) * (1.0 - (-elapsed * 10.0).exp());
        let moving = travel_speed > 0.04;
        // Foot support, stride, facing and the visible pose must sample the same phase.
        let previous_action = anim.action;
        if let Some((m, t)) = previous_action {
            let t = t + elapsed / m.duration();
            anim.action = (t < 1.0).then_some((m, t));
        }
        // A recovering physical attack can return its grounded legs to live
        // travel before the remaining upper-body cue expires.
        let walking_out_of_strike = recovery_walk_support(&rig, &anim, moving);
        let walking_during_cue = beast_cue_walk_support(&rig, &anim, moving);
        let recovered = previous_action.is_some_and(|(action, _)| {
            action.uses_ground_contact_handoff()
                && match strike_entry_support(&rig) {
                    Some(StrikeEntrySupport::Biped) => true,
                    // A stationary peck has already returned its legs to
                    // the ordinary stance. Its first independent walk
                    // must not replace the gait with a late recovery swing.
                    // A kick or travel already underway still owns a
                    // presented support pose if a long update skips overlap.
                    Some(StrikeEntrySupport::Bird) => bird_kick(action) || previous_speed >= 0.005,
                    _ => false,
                }
        }) && anim.action.is_none();
        if anim.airborne || anim.flight > 0. {
            anim.advance_flight(elapsed, delta.y, placed);
        }
        // Fliers never touch the floor; a rooted plant never steps.
        let supported = matches!(
            rig.plan,
            Plan::Biped | Plan::Bird | Plan::Quadruped | Plan::Centaur
        ) && (rig.plan != Plan::Biped || rig.joint(J::LegL).is_some())
            && !rig.style.flies()
            && anim.flight == 0.
            && !ghost
            && !placed
            && delta.y.abs() <= 0.001
            && !anim.quiet
            && (uses_walk_support(&rig, &anim) || walking_out_of_strike || walking_during_cue)
            && anim.dead.is_none();
        // A flinch or a sidestep keeps the feet where they stand: dropping
        // their support would snap them from the floor in a single frame.
        if !supported || anim.contacts.rig != rig.joint(J::Lift) {
            anim.contacts = WalkContacts::default();
        }
        // Shorter slow steps need a correspondingly shorter distance cycle.
        // The support solve itself is not weakened a second time by speed.
        let stride = if supported {
            walk_stride(anim.speed)
        } else {
            1.0
        };
        anim.walk += step * TAU * 0.9 * rig.stride / (rig.scale.max(0.2) * stride);
        if supported
            && moving
            && !parked
            && anim.contacts.rig.is_none()
            && (walking_out_of_strike || recovered || walking_during_cue)
            && (walking_during_cue || two_foot_recovery_cadence(&rig).is_some())
            && anim.hurt.is_none_or(|phase| phase < 0.0)
            && anim.dodge.is_none_or(|phase| phase < 0.0)
            && anim.fallen == 0.0
        {
            seed_recovery_walk(&rig, &mut anim, last, moved, &joints);
        }
        let steer = match anim.action {
            None => true,
            Some(_) if walking_during_cue => !anim.action_has_target,
            // Compatible hand/head cues do not own travel facing, even
            // on rigs whose locomotion has no biped or quadruped anchors.
            // Rooted performances and explicit target aim stay distinct.
            Some((action, _)) if action.upper_body_stride_cue() => {
                !matches!(rig.plan, Plan::Rooted | Plan::Marker) && !anim.action_has_target
            }
            _ => false,
        };
        if moving && steer && anim.dead.is_none() {
            anim.target_yaw = Some(moved.x.atan2(moved.z));
        }
        // Scene death chooses a corridor-aware heading during the negative
        // pre-roll. Consume that target before the fall, then freeze facing;
        // zero/settled death must still discard stale locomotion targets.
        if anim.dead.is_some_and(|phase| phase >= 0.0) {
            anim.target_yaw = None;
        }
        let turn = if let Some(goal) = anim.target_yaw {
            let mut d = (goal - anim.yaw) % TAU;
            if d > PI {
                d -= TAU;
            } else if d < -PI {
                d += TAU;
            }
            // A cue resuming real travel starts with the locomotion
            // speed already used to blend the gait. Ease movement-driven
            // steering with that same physical blend, rather than
            // pivoting a newly captured display stance at full speed.
            // Explicit target aim retains its separate facing contract.
            let turn_speed = if moving && walking_during_cue && !anim.action_has_target {
                ease(anim.speed * 4.0)
            } else {
                1.0
            };
            anim.yaw += d * (1.0 - (-elapsed * 12.0 * turn_speed).exp());
            d
        } else {
            0.0
        };
        if ghost {
            anim.ghost_climb = if placed || anim.dead.is_some() {
                0.0
            } else {
                (delta.y / elapsed.max(1e-4) / (2.5 * rig.scale.max(0.2))).clamp(-1.0, 1.0)
            };
            if placed {
                anim.ghost_bank = 0.0;
            } else {
                // Bank only while traveling, not when an idle ghost aims.
                // Keep the chest from snapping as the next step turns it.
                let turn = if anim.dead.is_none() && anim.action.is_none() {
                    turn.clamp(-1.0, 1.0) * ease(anim.speed * 3.0)
                } else {
                    0.0
                };
                anim.ghost_bank += (turn - anim.ghost_bank) * (1.0 - (-dt * 10.0).exp());
            }
        }
        anim.time += elapsed;
        anim.hurt = anim.hurt.map(|t| t + elapsed).filter(|t| *t < 0.4);
        anim.dodge = anim.dodge.map(|t| t + elapsed).filter(|t| *t < 0.45);
        anim.previous_hurt = anim.previous_hurt.map(|t| t + elapsed).filter(|t| *t < 0.4);
        anim.previous_dodge = anim
            .previous_dodge
            .map(|t| t + elapsed)
            .filter(|t| *t < 0.45);
        let death_motion = anim.death_motion;
        if let Some(d) = anim.dead.as_mut() {
            *d = death_motion.advance(*d, elapsed);
            anim.fallen = death_motion.fall(*d);
        } else {
            // A revived creature gets up over most of a second.
            anim.fallen = (anim.fallen - elapsed / 0.8).max(0.0);
        }
        // Keep reaction clocks moving, but don't consume pose or cloth slots.
        // Reclaim finished jobs without publishing a hidden frame. Re-entry
        // resets presentation, including any solve still away at that point.
        if parked {
            if let Some(hair) = rig.hair.as_mut().filter(|hair| hair.is_away()) {
                let _ = hair.receive(false);
                parked_jobs += usize::from(hair.is_away());
            }
            continue;
        }
        // Resolve actual attachments once for all idle gesture decisions.
        held.sample(&rig, &mut anim);
        let fun = anim.antic_strength(fun);
        // Clothing and loose hair share a close-up boundary. A portrait
        // shows this same rig at full size regardless of world distance.
        let distance = if portrait == Some(entity) {
            0.0
        } else {
            eye.map_or(0.0, |eye| eye.distance(at))
        };
        let idle = !placed
            && anim.flight == 0.
            && !anim.airborne
            && !moving
            && delta.y.abs() <= 0.001
            && turn.abs() < 0.01
            && anim.speed < 0.005
            && anim.contacts.blend < 0.01
            && anim.action.is_none()
            && anim.hurt.is_none()
            && anim.dodge.is_none()
            && anim.dead.is_none()
            && anim.fallen == 0.0
            && anim.rest > 0.99
            && anim.trick.is_none()
            && (fun == 0.0 || antic(&anim, &rig).0 == 0.0);

        let beyond_close = body.filter(|b| !b.own && distance > 3.0 * b.height.max(1.0));
        let detail = beyond_close.map_or(ContactDetail::Surface, |b| {
            let height = b.height.max(1.0);
            // Only a resting figure can use its projected size to reduce work.
            // Use the actual viewport so changes in render scale count once.
            let pixels = projection.filter(|_| idle).map_or(f32::INFINITY, |view| {
                view.pixels(at + Vec3::Y * (b.height * 0.5), height)
            });
            if distance > 10.0 * height || pixels < 128.0 {
                ContactDetail::Distant
            } else if distance > 6.0 * height || pixels < 144.0 {
                ContactDetail::Chains
            } else {
                ContactDetail::Surface
            }
        });
        let idle_outfit = idle && (!rig.hip_garments.is_empty() || !rig.cloaks.is_empty());
        let eligible = idle_outfit && detail != ContactDetail::Surface;
        // Larger nearby figures check every pose at half the distant tolerance.
        let nearby = idle_outfit && !eligible && beyond_close.is_some();

        // Schedule the whole outfit together. Overlays with a dependent
        // contact solve must always receive this frame's baseline.
        // The player never skips a pose check. With a measured viewport,
        // allow at most an eighth of a pixel of idle drift at body depth.
        let player_limit = body
            .filter(|b| b.own && idle_outfit && distance > 3.0 * b.height.max(1.0))
            .zip(projection)
            .map_or(0.0, |(b, view)| {
                let center = at + Vec3::Y * (b.height * 0.5);
                (publication::DISTANT_TOLERANCE * 0.5).min(0.125 / view.pixels(center, rig.scale))
            });
        let was_paced = anim.idle_hip_wait.is_some();
        let fit_hips = if rig.hip_garments.is_empty() {
            true
        } else {
            let can_reuse = (eligible || nearby || player_limit > 0.0)
                && scheduling.render.as_deref().is_some_and(|p| p.pace_hips)
                && rig.robe.is_none()
                && rig.aprons.is_empty()
                && rig.hip_garments.iter().all(skirt_motion::Panel::fitted);
            // The first weight transfer bends both knees quickly. Check
            // each pose until the stance settles, then stagger idle cloth.
            let entering = stance::relaxed(rig.style) && anim.time < stance::ENTRY_SECONDS;
            let due = entering || hip_ordinal % 3 == slot;
            hip_ordinal += 1;
            fit_idle_layer(
                &mut anim.idle_hip_wait,
                can_reuse,
                !eligible || due,
                elapsed,
            )
        };
        // Re-enter the automatic budget with a full fit, including after
        // switching from an explicit cloak policy.
        if scheduling.cloaks.is_some() || policy != Some(CloakPolicy::Auto) {
            anim.idle_cloak_wait = None;
        }
        let fit_cloaks = if rig.cloaks.is_empty() {
            true
        } else {
            let ordinal = cloaked;
            cloaked += 1;
            if let Some(pacing) = &scheduling.cloaks {
                pacing.fits(ordinal)
            } else if policy == Some(CloakPolicy::Priority) {
                let fit = slots.fits(entity, body.is_some_and(|b| b.own));
                anim.cloak_skips = if fit {
                    0
                } else {
                    anim.cloak_skips.saturating_add(1)
                };
                fit
            } else if policy == Some(CloakPolicy::Auto) {
                fit_idle_layer(
                    &mut anim.idle_cloak_wait,
                    eligible,
                    ordinal % 3 == slot,
                    elapsed,
                )
            } else {
                true
            }
        };
        let hip_tolerance = if !was_paced || anim.idle_hip_wait.is_none() {
            0.0
        } else if player_limit > 0.0 {
            player_limit
        } else if nearby {
            publication::DISTANT_TOLERANCE * 0.5
        } else {
            publication::DISTANT_TOLERANCE
        };
        // A distant player can also wear a supported back sheet. Limit
        // authored swing drift at the actor center to a quarter render pixel.
        // Portraits have distance zero and never share this approximation.
        let cloak_tolerance = if fit_cloaks
            && idle
            && !rig.cloaks.is_empty()
            && matches!(policy, Some(CloakPolicy::Auto | CloakPolicy::Interval(1..)))
        {
            body.filter(|b| distance > 3.0 * b.height.max(1.0))
                .map_or(0.0, |b| {
                    let limit = if eligible {
                        publication::DISTANT_TOLERANCE
                    } else {
                        publication::DISTANT_TOLERANCE * 0.5
                    };
                    projection.map_or(if b.own { 0.0 } else { limit }, |view| {
                        let center = at + Vec3::Y * (b.height * 0.5);
                        limit.min(0.25 / view.pixels(center, rig.scale))
                    })
                })
        } else {
            0.0
        };
        let hair = present_pose(
            &mut rig,
            &mut anim,
            fun,
            dt,
            elapsed,
            supported,
            moving,
            &mut meshes,
            &mut joints,
            profile.as_deref_mut(),
            ClothFits {
                hips: fit_hips,
                hip_tolerance,
                cloaks: fit_cloaks,
                cloak_tolerance,
            },
        );
        if let Some(pose) = hair {
            wearers.push(HairWearer {
                rig,
                pose,
                distance,
                detail,
                idle,
            });
        }
    }
    if let Some(pacing) = scheduling.cloaks.as_deref_mut() {
        pacing.finish_frame(cloaked);
    }
    if background {
        solve_hair(
            wearers,
            parked_jobs,
            dt,
            &joints,
            &mut meshes,
            profile.as_deref_mut(),
        );
    } else if !wearers.is_empty() {
        let started = profile.as_ref().map(|_| std::time::Instant::now());
        if let Some(profile) = profile.as_deref_mut() {
            profile.hair_contact_frames += wearers.len() as u64;
        }
        super::hair_contact::place_group(
            wearers
                .iter_mut()
                .map(|w| w.pose.prepare(&mut w.rig, &joints)),
            dt,
            &mut meshes,
            profile.as_deref_mut().map(|p| &mut p.hair_phases),
        );
        record_phase(&mut profile.as_deref_mut(), 3, started);
    }
}

struct HairWearer<'a> {
    rig: Mut<'a, Rig>,
    pose: HairPose,
    distance: f32,
    detail: ContactDetail,
    idle: bool,
}

struct HairPose {
    frame: Affine3A,
    shared: Option<Vec<visual_contact::Cylinder>>,
}

fn posed_contacts(
    rig: &Rig,
    joints: &Query<&mut Transform, Without<Rig>>,
) -> Vec<visual_contact::Cylinder> {
    visual_contact::posed(&rig.visual_contacts, |joint| {
        rig.joint(joint)
            .and_then(|entity| joints.get(entity).ok())
            .map(Transform::compute_affine)
    })
}

impl HairPose {
    // Read this frame's joints only when a solve starts. A fitted cloak
    // already sampled them, so transfer its contact list when available.
    fn prepare<'a>(
        &mut self,
        rig: &'a mut Rig,
        joints: &Query<&mut Transform, Without<Rig>>,
    ) -> (&'a mut hair_contact::HairRig, Affine3A) {
        let contacts = self
            .shared
            .take()
            .unwrap_or_else(|| posed_contacts(rig, joints));
        let hair = rig.hair.as_mut().expect("only wearers prepare hair");
        hair.set_contacts(contacts);
        (hair, self.frame)
    }
}

/// Background hair: write the solves that have finished, then send the
/// wearers that waited longest to the free workers (see `hair_budget`).
fn solve_hair(
    mut wearers: Vec<HairWearer<'_>>,
    mut busy: usize,
    dt: f32,
    joints: &Query<&mut Transform, Without<Rig>>,
    meshes: &mut Assets<Mesh>,
    mut profile: Option<&mut MotionProfile>,
) {
    if wearers.is_empty() {
        return;
    }
    let started = profile.as_ref().map(|_| std::time::Instant::now());
    let waiting: Vec<_> = wearers
        .iter_mut()
        .map(
            |HairWearer {
                 rig,
                 pose,
                 distance,
                 detail,
                 idle,
             }| {
                let hair = rig.hair.as_mut().expect("only wearers of hair wait");
                if let Some(Some(solved)) = hair.receive(false) {
                    if let Some(profile) = profile.as_deref_mut() {
                        profile.hair_chain_solves +=
                            u64::from(solved.detail != ContactDetail::Surface);
                        profile.hair_distant_solves +=
                            u64::from(solved.detail == ContactDetail::Distant);
                        for (total, stage) in profile.hair_phases.iter_mut().zip(solved.stages()) {
                            *total += stage;
                        }
                    }
                    let reused = super::hair_contact::apply(solved, meshes, *detail);
                    if let Some(profile) = profile.as_deref_mut() {
                        profile.hair_mesh_reuses += reused;
                    }
                }
                hair.wait += dt;
                let wait = if hair.is_away() {
                    busy += 1;
                    0.0
                } else if *idle && hair.defer_idle(pose.frame, *detail, hair.wait) {
                    if let Some(profile) = profile.as_deref_mut() {
                        profile.hair_idle_deferrals += 1;
                    }
                    // Keep elapsed time for the next solve and its priority.
                    0.0
                } else {
                    hair.wait
                };
                super::hair_budget::Waiting {
                    wait,
                    distance: *distance,
                    distant: *detail != ContactDetail::Surface,
                }
            },
        )
        .collect();
    let workers =
        bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default).thread_num();
    let timing = profile.is_some();
    for index in super::hair_budget::choose(&waiting, workers.saturating_sub(busy)) {
        let HairWearer {
            rig, pose, detail, ..
        } = &mut wearers[index];
        let (hair, frame) = pose.prepare(rig, joints);
        if let Some(profile) = profile.as_deref_mut() {
            profile.hair_contact_frames += 1;
        }
        // A solve covers all the motion since the last one; the chain's
        // recovery is exponential in time, so it catches up.
        let step = hair.wait.min(super::hair_budget::MAX_STEP);
        hair.send(frame, step, timing, *detail);
    }
    record_phase(&mut profile, 3, started);
}

/// An explicit state/composition change needs a pose at the current timestamp.
/// Unlike a simulation step, this request never advances animation time.
#[derive(Component)]
pub(crate) struct PoseRefresh;

pub(crate) fn refresh_pose(
    mut commands: Commands,
    bored: Option<Res<Boredom>>,
    held: HeldSockets,
    mut rigs: Query<(Entity, &mut Rig, &mut Anim), With<PoseRefresh>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut joints: Query<&mut Transform, Without<Rig>>,
) {
    let fun = bored.map_or(0.0, |b| ease((b.0 - BORED_AFTER) / 3.0));
    for (entity, mut rig, mut anim) in &mut rigs {
        held.sample(&rig, &mut anim);
        let fun = anim.antic_strength(fun);
        // A replacement rig cannot inherit another rig's foot ownership.
        if anim.contacts.rig != rig.joint(J::Lift) {
            anim.contacts = WalkContacts::default();
        }
        let supported = anim.contacts.rig.is_some()
            && (uses_walk_support(&rig, &anim)
                || recovery_walk_support(&rig, &anim, false)
                || beast_cue_walk_support(&rig, &anim, false))
            && anim.dead.is_none();
        // A zero-time refresh must not turn a live stride into a stop.
        let moving = supported && anim.contacts.settle.is_none();
        let frame = present_pose(
            &mut rig,
            &mut anim,
            fun,
            0.0,
            0.0,
            supported,
            moving,
            &mut meshes,
            &mut joints,
            None,
            ClothFits {
                hips: true,
                hip_tolerance: 0.0,
                cloaks: true,
                cloak_tolerance: 0.0,
            },
        );
        if let Some(mut pose) = frame {
            let (hair, frame) = pose.prepare(&mut rig, &joints);
            super::hair_contact::place(hair, frame, 0.0, &mut meshes);
        }
        commands.entity(entity).remove::<PoseRefresh>();
    }
}

struct ClothFits {
    hips: bool,
    hip_tolerance: f32,
    cloaks: bool,
    cloak_tolerance: f32,
}

#[allow(clippy::too_many_arguments)]
fn present_pose(
    rig: &mut Rig,
    anim: &mut Anim,
    fun: f32,
    dt: f32,
    elapsed: f32,
    supported: bool,
    moving: bool,
    meshes: &mut Assets<Mesh>,
    joints: &mut Query<&mut Transform, Without<Rig>>,
    mut profile: Option<&mut MotionProfile>,
    fits: ClothFits,
) -> Option<HairPose> {
    if let Some(profile) = profile.as_deref_mut() {
        profile.rigs += 1;
        if !rig.hip_garments.is_empty() {
            profile.hip_wearers += 1;
        }
        if !rig.cloaks.is_empty() {
            profile.cloak_wearers += 1;
            profile.cloak_fits += usize::from(fits.cloaks);
        }
    }
    let started = profile.as_ref().map(|_| std::time::Instant::now());
    let mut pose = pose(rig, anim, fun, dt, supported, moving);
    let mobile_transfer = transition::apply(anim, moving, rig, &mut pose, elapsed, joints);
    if dt > 0.0 {
        let braking = anim.contacts.settle.is_some();
        anim.contacts.strike_entry = if supported && (moving || braking) {
            strike_entry_from_walk(&pose, rig, anim)
        } else {
            None
        };
    }
    for j in 0..JOINTS {
        if let Some(e) = rig.joints[j] {
            if let Ok(mut transform) = joints.get_mut(e) {
                let (translation, rotation) = if j == J::Lift as usize {
                    // Lunges and falls are in the creature's own frame.
                    let facing = Quat::from_rotation_y(anim.yaw);
                    (facing * pose.off[j] * rig.scale, facing * pose.rot[j])
                } else {
                    (rig.rest[j] + pose.off[j], pose.rot[j])
                };
                publication::joint(&mut transform, translation, rotation);
            }
        }
    }
    let drape_drive =
        (rig.veil.is_some() || !rig.drapes.is_empty()).then(|| DrapeDrive::sample(anim));
    if let (Some(veil), Some(drive)) = (&mut rig.veil, drape_drive) {
        // The train is skinned to the fixed crown and the torso, unlike the
        // other drapes. It shares the gait drive but hinges and rests on its
        // own floor-supporting frame.
        veil.follow_motion(drive.veil_rotation(), dt);
        let frame = |j: J| {
            Affine3A::from_rotation_translation(
                pose.rot[j as usize],
                rig.rest[j as usize] + pose.off[j as usize],
            )
        };
        // Up and the floor height are unchanged by the actor's facing yaw.
        // These matrices keep the animated sheet in actor-local floor space.
        let lift = Affine3A::from_rotation_translation(
            pose.rot[J::Lift as usize],
            pose.off[J::Lift as usize] * rig.scale,
        ) * Affine3A::from_scale(Vec3::splat(rig.scale));
        let torso = lift * frame(J::Hips) * frame(J::Torso);
        let scale = Affine3A::from_scale(super::anatomy::storybook_part(Plan::Biped, J::Torso));
        let head = torso
            * frame(J::Head)
            * Affine3A::from_translation(-rig.rest[J::Head as usize])
            * scale;
        if let Ok(mut transform) = joints.get_mut(veil.train) {
            // Negative phase only faces the body for corridor clearance;
            // floor support is continuous even before the death begins.
            let train = veil.pose(torso * scale, head, anim.death_fall());
            publication::joint(&mut transform, train.translation, train.rotation);
        }
    }
    record_phase(&mut profile, 0, started);
    // Retained skirt layers must expose their current synchronized transform
    // before the robe/outer-panel contact solver consumes them.
    let started = profile.as_ref().map(|_| std::time::Instant::now());
    place_segments(rig, anim, &pose, joints);
    if let Some(weight) = mobile_transfer {
        transition::publish_mobile(rig, anim, weight, joints);
    }
    if let Some(drive) = drape_drive {
        swing_drapes(rig, drive, dt, joints);
    }
    // The nape must counter-rotate on every pivot change, including on
    // frames where the CPU garment scheduler skips contact fitting.
    if let Some(skin) = &rig.high_back {
        if let Ok(pivot) = joints.get(skin.pivot) {
            if let Some(profile) = profile.as_deref_mut() {
                profile.cloak_wearers += 1;
                profile.skinned_cloaks += 1;
            }
            skin.pose(pivot.rotation, |id, rot| {
                if let Ok(mut row) = joints.get_mut(id) {
                    publication::rotation(&mut row, rot);
                }
            });
        }
    }
    if !rig.ghost_cloth.is_empty() {
        super::ghost_motion::swing(&rig.ghost_cloth, anim, dt, joints);
    }
    if fits.hips && !rig.hip_garments.is_empty() {
        let roots = [rig.rest[J::LegL as usize], rig.rest[J::LegR as usize]];
        let legs = [J::LegL, J::LegR].map(|j| {
            Affine3A::from_rotation_translation(
                pose.rot[j as usize],
                rig.rest[j as usize] + pose.off[j as usize],
            )
        });
        let pivot = rig.rest[J::Torso as usize];
        let torso = Affine3A::from_rotation_translation(
            pose.rot[J::Torso as usize],
            pivot + pose.off[J::Torso as usize],
        ) * Affine3A::from_translation(-pivot);
        // Ease out with the last supported step, including when an action
        // interrupts it. An action cue alone must not snap the skirt shut.
        let cloth_travel = ease((anim.speed - 0.006) * 10.0).max(ease(anim.contacts.blend));
        // Active supported actions, reactions and gestures already ease the leg pose.
        // Do not fade that contact a second time with locomotion speed.
        let cloth_motion = if pose.posed_leg_support {
            1.0
        } else {
            cloth_travel
        };
        let pressure = rig
            .hip_garments
            .iter()
            .filter_map(skirt_motion::Panel::leg_relief)
            .map(|profile| profile.pose_weight(cloth_motion))
            .fold(0.0_f32, f32::max);
        let radial_contact = rig
            .hip_garments
            .iter()
            .any(skirt_motion::Panel::has_radial_thigh_contact);
        let shin_contact = rig
            .hip_garments
            .iter()
            .any(skirt_motion::Panel::has_shin_contact);
        let shin_frames = || {
            [0, 1].map(|i| {
                let (_, shin, _) = BIPED_LEGS[i];
                (legs[i]
                    * Affine3A::from_rotation_translation(
                        pose.rot[shin as usize],
                        rig.rest[shin as usize] + pose.off[shin as usize],
                    ))
                .inverse()
            })
        };
        let relief = (anim.dead.is_none() && (pressure > 0.0 || shin_contact)).then(|| {
            let leg_points = |i: usize| {
                let (_, shin, foot) = BIPED_LEGS[i];
                let sk = rig.rest[shin as usize];
                let fk = rig.rest[foot as usize];
                let knee = legs[i].transform_point3(sk + pose.off[shin as usize]);
                let ankle = knee
                    + legs[i].transform_vector3(
                        pose.rot[shin as usize] * (fk + pose.off[foot as usize]),
                    );
                (knee - roots[i] - sk, ankle - roots[i] - sk - fk)
            };
            let [left, right] = [0, 1].map(leg_points);
            let knee_y = roots[0].y + rig.rest[J::ShinL as usize].y;
            super::skirt_motion::ReliefLegs {
                upper_strength: if radial_contact { pressure } else { 0.0 },
                knee_y,
                ankle_y: knee_y + rig.rest[J::FootL as usize].y,
                knee: [left.0, right.0].map(|d| d * pressure),
                ankle: [left.1, right.1].map(|d| d * pressure),
                shin: shin_contact.then(|| super::skirt_motion::ShinPose {
                    frames: shin_frames(),
                    strength: 1.0,
                }),
            }
        });
        let relief = if anim.dead.is_some() {
            rig.hip_relief.and_then(|last| {
                last.settling(dt, (shin_contact && last.shin.is_some()).then(shin_frames))
            })
        } else {
            relief
        };
        // Decay logical relief even when a distant fit reuses the last
        // uploaded mesh. The publication cache is not an animation clock.
        rig.hip_relief = relief;
        let fit = super::skirt_motion::place(
            &mut rig.hip_garments,
            roots,
            legs,
            torso,
            relief,
            |entity| joints.get(entity).ok().map(Transform::compute_affine),
            meshes,
            fits.hip_tolerance,
        );
        if let Some(profile) = profile.as_deref_mut() {
            profile.hip_fits += 1;
            profile.hip_reuses += usize::from(!matches!(fit, skirt_motion::Fit::Published));
            profile.hip_bound_reuses += usize::from(matches!(fit, skirt_motion::Fit::Bounded));
        }
    }
    record_phase(&mut profile, 2, started);
    let has_apron = !rig.aprons.is_empty();
    let has_lower_cloth = rig.robe.is_some() || has_apron;
    let Rig { rest, robe, .. } = rig;
    let started = (profile.is_some() && has_lower_cloth).then(std::time::Instant::now);
    if let Some(robe) = robe {
        robe.update_layer_transforms(&|entity| joints.get(entity).ok().map(|t| t.compute_affine()));
        super::robe::place(robe, rest, &pose.rot, &pose.off, meshes);
    }
    if has_apron {
        let support = super::visual_contact::posed_triangles(&rig.apron_contacts, |joint| {
            rig.joint(joint)
                .and_then(|e| joints.get(e).ok())
                .map(Transform::compute_affine)
        });
        super::apron::place(
            &mut rig.aprons,
            rig.robe.as_ref(),
            &support,
            &rig.hip_garments,
            &rig.skirt_layers,
            |entity| joints.get(entity).ok().map(Transform::compute_affine),
            meshes,
        );
    }
    record_phase(&mut profile, 1, started);
    let started = profile.as_ref().map(|_| std::time::Instant::now());
    let fit_cloaks = fits.cloaks;
    let needs_cloth_contacts = fit_cloaks && rig.cloaks.iter().any(|cloak| cloak.needs_contacts());
    let contacts = needs_cloth_contacts.then(|| posed_contacts(rig, joints));
    let cloth_surface = needs_cloth_contacts.then(|| {
        std::sync::Arc::new(super::cloak::ContactSurface::new(
            super::visual_contact::posed_triangles(&rig.visual_contacts, |joint| {
                rig.joint(joint)
                    .and_then(|entity| joints.get(entity).ok())
                    .map(Transform::compute_affine)
            }),
        ))
    });
    let head_surface = (needs_cloth_contacts && !rig.cloth_head_contacts.is_empty()).then(|| {
        std::sync::Arc::new(super::cloak::ContactSurface::new(
            super::visual_contact::posed_triangles(&rig.cloth_head_contacts, |joint| {
                rig.joint(joint)
                    .and_then(|entity| joints.get(entity).ok())
                    .map(Transform::compute_affine)
            }),
        ))
    });
    for cloak in rig.cloaks.iter_mut().filter(|_| fit_cloaks) {
        if cloak.needs_contacts() {
            cloak.set_contacts(contacts.as_ref().expect("wrapped cloak contacts").clone());
            if let Some(surface) = &cloth_surface {
                cloak.set_contact_surface(surface.clone());
            }
            if let Some(surface) = &head_surface {
                cloak.set_head_surface(surface.clone());
            }
        }
    }
    if fit_cloaks {
        let rotation = |entity| joints.get(entity).ok().map(|transform| transform.rotation);
        // The pivot still animates every frame. Only defer rebuilding the
        // private mesh for small idle movements against static support.
        let reuse = match rig.cloaks.as_slice() {
            [sheet] if fits.cloak_tolerance > 0.0 => rotation(sheet.entity)
                .is_some_and(|rot| sheet.reuse_idle_swing(rot, fits.cloak_tolerance)),
            _ => false,
        };
        if reuse {
            if let Some(profile) = profile.as_deref_mut() {
                profile.cloak_reuses += 1;
            }
        } else {
            super::cloak::place_layers(&mut rig.cloaks, rotation, meshes);
        }
    }
    record_phase(&mut profile, 2, started);
    let started = (profile.is_some() && rig.hair.is_some()).then(std::time::Instant::now);
    let head = rig
        .joint(J::Head)
        .and_then(|entity| joints.get(entity).ok())
        .map(Transform::compute_affine);
    let mut deferred = None;
    if let (Some(head), Some(hair)) = (head, &rig.hair) {
        if let Ok(drape) = joints.get(hair.entity) {
            if let Some(profile) = profile.as_deref_mut() {
                profile.hair_wearer_frames += 1;
            }
            deferred = Some(HairPose {
                frame: head * drape.compute_affine(),
                shared: contacts,
            });
        }
    }
    record_phase(&mut profile, 3, started);
    deferred
}

/// Shared locomotion cues for hanging cloth and hair. The desired swing is
/// separate from a piece's attachment, inertia and floor-support geometry.
#[derive(Clone, Copy)]
struct DrapeDrive {
    walk: f32,
    turning: f32,
    stir: f32,
    stride: f32,
    phase: f32,
}

impl DrapeDrive {
    fn sample(a: &Anim) -> Self {
        let alive = if a.dead.is_none() { 1.0 } else { 0.0 };
        Self {
            walk: ease(a.speed * 4.0) * alive,
            turning: a.target_yaw.map_or(0.0, |goal| {
                ((goal - a.yaw + PI).rem_euclid(TAU) - PI).clamp(-1.0, 1.0)
            }) * alive,
            stir: (a.time * 1.3 + a.seed).sin() * alive,
            stride: a.walk.sin(),
            phase: a.walk,
        }
    }

    fn rotation(self, kind: Drape) -> Quat {
        let Self {
            walk,
            turning,
            stir,
            stride,
            phase,
        } = self;
        match kind {
            Drape::Cloak => {
                Quat::from_rotation_x(0.3 * walk + 0.05 * stride.abs() * walk + 0.012 * stir)
                    * Quat::from_rotation_z(0.3 * turning + 0.04 * stride * walk)
            }
            Drape::Skirt(length) => {
                let give = 1.0 / (1.0 + 2.5 * length);
                Quat::from_rotation_z((0.09 * stride * walk + 0.2 * turning) * give)
                    * Quat::from_rotation_x((0.1 * walk + 0.008 * stir) * give)
            }
            Drape::Hair => {
                // Back from the crown, with a lift on every step and a
                // smaller lateral swing against a turn.
                let step = (phase * 2.0).cos();
                Quat::from_rotation_x(0.1 * walk + 0.025 * step * walk + 0.012 * stir)
                    * Quat::from_rotation_z(0.16 * turning + 0.035 * stride * walk)
            }
        }
    }

    /// Long, floor-length sheets keep the upper attachment still and
    /// respond more gently than a shoulder-length cape. An idle look
    /// toward a target is not locomotion and cannot kick the train aside.
    fn veil_rotation(self) -> Quat {
        Quat::from_rotation_x((0.10 + 0.025 * self.stride.abs()) * self.walk)
            * Quat::from_rotation_z((0.13 * self.turning + 0.022 * self.stride) * self.walk)
    }
}

/// Follow a desired drape angle with the same exponential, frame-rate
/// independent response as the original hanging-cloth motion.
pub(in crate::creatures) fn follow_drape(current: Quat, target: Quat, dt: f32) -> Quat {
    current.slerp(target, 1.0 - (-dt * 7.0).exp())
}

/// Hanging layers fitted around the same waist keep their relative
/// placement. Independently hung cloaks, hair and peplums keep their
/// own response to the common drive.
fn swing_drapes(
    rig: &Rig,
    drive: DrapeDrive,
    dt: f32,
    joints: &mut Query<&mut Transform, Without<Rig>>,
) {
    if rig.drapes.is_empty() {
        return;
    }
    let layered_length = rig
        .drapes
        .iter()
        .filter_map(|(entity, kind)| match kind {
            Drape::Skirt(length) if rig.skirt_layers.contains(entity) => Some(*length),
            _ => None,
        })
        .reduce(f32::max);
    for &(e, kind) in &rig.drapes {
        let kind = match kind {
            Drape::Skirt(length) if rig.skirt_layers.contains(&e) => {
                Drape::Skirt(layered_length.unwrap_or(length))
            }
            _ => kind,
        };
        if let Ok(mut transform) = joints.get_mut(e) {
            let rotation = follow_drape(transform.rotation, drive.rotation(kind), dt);
            publication::rotation(&mut transform, rotation);
        }
    }
}

fn pose(rig: &Rig, a: &mut Anim, fun: f32, dt: f32, supported: bool, moving: bool) -> Pose {
    let mut p = Pose::new();
    // Once a fall starts, ordinary breathing and gait cannot move the body
    // underneath its death pose. The fall itself is the only moving layer.
    let alive = if a.dead.is_none() { 1.0 } else { 0.0 };
    let s = a.speed * alive;
    let w = a.walk * alive;
    let breath = (a.time * 1.8 + a.seed).sin() * alive;
    let reaction = stance::Reaction::sample(a);
    let (m, t) = a
        .action
        .filter(|_| a.dead.is_none())
        .map_or((None, 0.0), |(m, t)| (Some(m), t));
    if m.is_none() || !valid_strike_entry(rig, a, t) {
        a.strike_entry = None;
    }
    // At rest each creature idles in its own way, fading out as it moves or acts.
    // Fidgets belong to rest. Normal travelling speeds already have a full
    // gait even though speed is normalized against a much faster run.
    let settled = f32::from(u8::from(m.is_none() && a.dead.is_none()));
    // Idle fidgets fade out as an action begins and back in after it ends,
    // rather than switching off and on in a single frame mid-gesture.
    a.rest += (settled - a.rest) * (1.0 - (-dt * 7.0).exp());
    // Retain the blend for revival, but living layers stop when death starts.
    // Real deaths can retain rest = 1, unlike discovered corpse construction.
    let calm = (1.0 - ease(s * 4.0).max(a.contacts.blend)) * a.rest * alive;
    // Once an action owns the legs, a reaction must not change their
    // remaining idle blend (in particular during the airborne tuck).
    let standing = calm * m.map_or(1., |_| 1. - ease(t / ACTION_SUPPORT_IN));
    let mut bird_plant = 0.0;
    if calm > 0.0
        && !a.quiet
        && !rig.style.trailing_ghost()
        && rig.model != CreatureModel::BileDemon
    {
        let time = a.time + a.seed * 3.7;
        let gesture = calm - standing * reaction.gesture_release();
        if !rogue::idle(&mut p, rig, time, a, gesture) {
            if rig.plan == Plan::Bird {
                bird_plant = idle_ground_bird(&mut p, time, gesture);
            } else {
                idle(&mut p, rig, time, a.seed, gesture, a);
            }
        }
    }
    let dance = antic_frame::apply(&mut p, rig, a, fun, calm, moving, dt);
    let world_walk = supported && (moving || a.contacts.rig.is_some());
    let four_foot_jump = m == Some(Move::Jump) && four_foot_support(rig);
    let trick = dance.map_or_else(|| a.trick.map_or(0., AnticFrame::weight), |(_, k)| k);
    let resting = standing * (1. - trick);
    if resting > 0. && !a.quiet {
        stance::poise(&mut p, rig, a, resting * (1. - reaction.gesture_release()));
    }
    match rig.plan {
        Plan::Biped if rig.style.trailing_ghost() => {
            biped_pose(
                &mut p,
                rig,
                0.0,
                w,
                breath,
                m.map(|m| (m, t)),
                a.carriage,
                a.hands(rig),
            );
            if a.dead.is_none() {
                ghost_hover(&mut p, a.time, a.seed, s, a.ghost_bank, ghost_arms_free(m));
            }
        }
        // The crawling body has no standing gait or upright wrist pose.
        Plan::Biped if rig.model == CreatureModel::BileDemon => {}
        Plan::Biped => biped_pose(
            &mut p,
            rig,
            s,
            w,
            breath,
            m.map(|m| (m, t)),
            a.carriage,
            a.hands(rig),
        ),
        Plan::Bird if rig.style.flies() => {
            if a.dead.is_none() {
                rogue::flier_pose(&mut p, rig.style, a.time, a.seed, s, a.action);
            }
        }
        Plan::Bird => {
            bird_pose(&mut p, s, w, breath, m, t, !world_walk, bird_plant);
            if let Some(transfer) = a.strike_entry {
                beast_strike_entry_contacts(&mut p, rig, a, transfer, t);
            }
        }
        Plan::Quadruped | Plan::Centaur => {
            let plant = reaction.brace_beast(&mut p, rig, a, resting);
            quad_pose(
                &mut p,
                rig,
                s,
                w,
                breath,
                if four_foot_jump { None } else { m },
                t,
                !world_walk,
                plant,
                a.hands(rig),
            );
            if let Some(transfer) = a.strike_entry {
                beast_strike_entry_contacts(&mut p, rig, a, transfer, t);
            }
        }
        Plan::Rooted => {
            if rig.model != CreatureModel::Tentacle && a.dead.is_none() {
                rogue::rooted_pose(&mut p, a.time, a.seed, a.action);
            }
        }
        Plan::Arthropod | Plan::Serpent | Plan::Floater | Plan::Marker => {}
    }
    // Let the stride or action take over the supported resting stance.
    reaction.apply(&mut p, rig, a, resting);
    if !rig.style.trailing_ghost() {
        if world_walk {
            let base_y = p.off[J::Lift as usize].y;
            grounded_world_walk(&mut p, rig, a, dt, moving);
            if m == Some(Move::Jump) && rig.plan == Plan::Biped {
                grounded_jump(&mut p, rig, t, base_y);
            }
        } else if rig.plan == Plan::Biped && rig.joint(J::LegL).is_some() && a.dead.is_none() {
            if let Some(m) = m {
                grounded_action(&mut p, rig, a, m, t);
            } else if s > 0.0 {
                grounded_walk(&mut p, rig, a);
            }
        }
        if four_foot_jump {
            grounded_quadruped_jump(&mut p, rig, a, t);
        }
    }
    if let Some((progress, weight)) = dance {
        p.with_gesture_leg_support(rig, |p| macarena::perform(p, rig, progress, weight));
    }
    if rig.shield.is_some() {
        // Carry the weight on a bent elbow. Counter the arm's rotation at
        // the wrist so the shield faces forward even during a sidestep.
        let weight = (1. - trick) * (1. - a.death_fall());
        let brace = reaction.strength();
        let arm = J::ArmL as usize;
        let fore = J::ForeL as usize;
        let hand = J::HandL as usize;
        let lift = 0.18 + 0.08 * breath + 0.34 * brace;
        p.rot[arm] = p.rot[arm].slerp(fwd(lift) * Quat::from_rotation_z(0.22), 0.82 * weight);
        p.rot[fore] = p.rot[fore].slerp(fwd(0.93 + 0.22 * brace), 0.88 * weight);
        let guard = (p.rot[arm] * p.rot[fore]).inverse()
            * Quat::from_rotation_y(0.12 - 0.18 * brace)
            * bow(-0.12 - 0.06 * breath);
        p.rot[hand] = p.rot[hand].slerp(guard, weight);
    }
    if matches!(rig.style, Style::Troll | Style::Orc | Style::Nymph)
        && rig.model != CreatureModel::BileDemon
        && !a.quiet
    {
        let uninterrupted = 1.0 - reaction.strength().max(m.map_or(0.0, |_| ease(t / 0.12)));
        rogue::contact_fidget(
            &mut p,
            rig,
            a,
            a.time + a.seed * 3.7,
            calm * uninterrupted * (1.0 - trick),
        );
    }
    if a.dead.is_some() || a.fallen > 0.0 {
        rogue::release_winged_display(&mut p, rig, a);
        death::settle(&mut p, rig, a);
        if let Some(phase) = a.dead {
            death::perform(&mut p, rig, a, phase);
            match rig.plan {
                Plan::Biped => rogue::release_biped_action(&mut p, rig, a),
                Plan::Rooted if rig.model != CreatureModel::Tentacle => {
                    rogue::release_rooted_pose(&mut p, a)
                }
                Plan::Bird if rig.style.flies() => rogue::release_flier_pose(&mut p, rig.style, a),
                Plan::Quadruped => release_quadruped_lunge(&mut p, rig, a),
                _ => {}
            }
        }
    }
    dungeon_motion::dungeon_motion(&mut p, rig, a);
    fall_contact::fit_heads(&mut p, rig, a.death_fall());
    fall_contact::fit_arthropod_floor(&mut p, rig, a.death_fall());
    pendant::fit(&mut p, rig);
    p
}

/// Shared contact timing for legs, pelvis and arms. Family differences change
/// the support duration and pickup, without changing distance-driven foot speed.
struct BipedGait {
    cadence: f32,
    stance: f32,
    clearance: f32,
    crouch: f32,
    arm: f32,
    bounce: f32,
}

// Keep contacts, swing and upper-body counterrotation on one clock.
// Stride already accounts for leg length and the creature's world scale.
fn travel_gait(rig: &Rig) -> BipedGait {
    use CreatureModel::*;
    let (cadence, stance, clearance, crouch, arm, bounce) = match rig.model {
        Giant => (1.06, 0.64, 0.14, 0.14, 0.29, 0.029),
        Goblin => (1.17, 0.53, 0.145, 0.135, 0.43, 0.024),
        Imp => (1.09, 0.51, 0.175, 0.10, 0.49, 0.038),
        DarkElf => (1.02, 0.60, 0.058, 0.12, 0.14, 0.005),
        HornedReaper => (1.12, 0.60, 0.12, 0.105, 0.24, 0.022),
        Skeleton => (1.14, 0.56, 0.155, 0.094, 0.31, 0.016),
        _ => return biped_gait(rig.style),
    };
    BipedGait {
        cadence,
        stance,
        clearance,
        crouch,
        arm,
        bounce,
    }
}

fn biped_gait(style: Style) -> BipedGait {
    let (cadence, stance, clearance, crouch, arm, bounce) = match style {
        Style::Guardian => (1.4, 0.67, 0.06, 0.085, 0.12, 0.008),
        Style::Yeti => (1.25, 0.65, 0.075, 0.1, 0.18, 0.012),
        Style::Zombie => (1.5, 0.67, 0.055, 0.11, 0.0, 0.009),
        Style::Hobgoblin => (1.15, 0.6, 0.095, 0.095, 0.27, 0.014),
        Style::Vampire => (1.18, 0.63, 0.065, 0.07, 0.18, 0.006),
        Style::Caster => (1.0, 0.57, 0.08, 0.075, 0.18, 0.011),
        Style::Sentinel => (1.0, 0.57, 0.09, 0.075, 0.2, 0.011),
        Style::Scout => (1.05, 0.55, 0.11, 0.08, 0.3, 0.013),
        Style::Orc => (1.12, 0.6, 0.09, 0.09, 0.26, 0.014),
        Style::Troll => (1.3, 0.64, 0.07, 0.1, 0.15, 0.012),
        Style::Leprechaun => (0.92, 0.52, 0.12, 0.07, 0.32, 0.018),
        Style::Nymph => (0.96, 0.53, 0.12, 0.07, 0.3, 0.016),
        Style::Medusa => (1.1, 0.6, 0.07, 0.07, 0.15, 0.008),
        // The dead glide, barely lifting their feet.
        Style::Phantom => (1.2, 0.62, 0.04, 0.05, 0.05, 0.004),
        Style::Wraith => (1.25, 0.63, 0.04, 0.05, 0.04, 0.004),
        _ => (1.0, 0.55, 0.11, 0.075, 0.28, 0.014),
    };
    BipedGait {
        cadence,
        stance,
        clearance,
        crouch,
        arm,
        bounce,
    }
}

const BIPED_LEGS: [(J, J, J); 2] = [(J::LegL, J::ShinL, J::FootL), (J::LegR, J::ShinR, J::FootR)];

/// A four-footed leap requires support sockets, not just a quadruped plan.
/// Grasping forelimbs keep their own presentation rules.
fn four_foot_support(rig: &Rig) -> bool {
    matches!(rig.plan, Plan::Quadruped | Plan::Centaur)
        && [J::HoofFL, J::HoofFR, J::HoofBL, J::HoofBR]
            .into_iter()
            .all(|foot| rig.joint(foot).is_some() && rig.supports(foot))
}

fn biped_rest_contacts(rig: &Rig) -> [Vec3; 2] {
    BIPED_LEGS.map(|(leg, shin, foot)| {
        rig.rest[J::Hips as usize]
            + rig.rest[leg as usize]
            + rig.rest[shin as usize]
            + rig.rest[foot as usize]
    })
}

fn biped_walk_contacts(rig: &Rig, a: &Anim) -> [Vec3; 2] {
    let gait = travel_gait(rig);
    let blend = ease(a.speed * 4.0);
    let mut contacts = biped_rest_contacts(rig);
    for (i, (leg, _, _)) in BIPED_LEGS.into_iter().enumerate() {
        let drag = rig.style == Style::Zombie && leg == J::LegR;
        let stance = gait.stance + if drag { 0.06 } else { 0.0 };
        let clearance = if drag { 0.018 } else { gait.clearance };
        let span = stance / (0.9 * rig.stride.max(0.1) * gait.cadence);
        let phase = a.walk * gait.cadence / TAU + i as f32 * 0.5;
        let (z, lift) = beast_step(phase, stance, span, clearance);
        contacts[i] += Vec3::new(0.0, lift, z) * blend;
    }
    let selection = if a.action.is_some() {
        WalkingCarriage::Native
    } else {
        a.carriage
    };
    let carriage = carriage::resolve(rig, selection);
    if carriage.narrowing > 0.0 {
        for contact in &mut contacts {
            contact.x *= 1.0 - carriage.narrowing * blend;
        }
    }
    contacts
}

/// Ankles follow a distance-driven support/return path. The same small solve
/// also supports action contacts; there is no separate set of attack leg lengths.
fn grounded_walk(p: &mut Pose, rig: &Rig, a: &Anim) {
    let gait = travel_gait(rig);
    let blend = ease(a.speed * 4.0);
    p.off[J::Lift as usize].y -= gait.crouch * blend;
    solve_biped_contacts(p, rig, &biped_walk_contacts(rig, a), blend);
}

fn walk_stride(speed: f32) -> f32 {
    ease(speed * 4.0).max(0.2)
}

#[derive(Clone, Copy)]
struct WalkLeg {
    body: J,
    thigh: J,
    shin: J,
    foot: J,
    rest: Vec3,
    floor: f32,
    phase: f32,
    stance: f32,
    span: f32,
    clearance: f32,
    bend: f32,
}

// The local preview and world-space contact solver must converge on
// diagonal pairs together. The hound stays low while the whelp bounds.
fn quadruped_step(rig: &Rig, speed: f32) -> (f32, f32) {
    use CreatureModel::*;
    match rig.model {
        Unicorn => (ease((speed - 0.13) / 0.29), 0.142),
        DragonWhelp => (ease((speed - 0.08) / 0.24), 0.128 * rig.legs),
        Hellhound => (ease((speed - 0.24) / 0.31), 0.062 * rig.legs),
        _ => (
            ease((speed - 0.38) / 0.45),
            if rig.style == Style::Unicorn {
                0.11
            } else {
                0.075 * rig.legs
            },
        ),
    }
}

fn quadruped_cadence(style: Style) -> f32 {
    // The compact Quagga needs shorter steps so the hind hoof does not
    // overtrack into the fore hoof. Let it complete steps more frequently at
    // the same travelling speed, rather than moving an already planted foot.
    if style == Style::Quagga {
        1.62
    } else {
        1.35
    }
}

/// The existing family timing, expressed once for the shared support memory.
fn walk_legs(rig: &Rig, a: &Anim) -> [Option<WalkLeg>; 4] {
    let mut legs = [None; 4];
    let mut add = |i: usize,
                   body: J,
                   thigh: J,
                   shin: J,
                   foot: J,
                   phase: f32,
                   stance: f32,
                   cadence: f32,
                   clearance: f32,
                   bend: f32,
                   floor: Option<f32>| {
        if rig.joint(foot).is_some() && rig.supports(foot) {
            let rest = rig.rest[body as usize]
                + rig.rest[thigh as usize]
                + rig.rest[shin as usize]
                + rig.rest[foot as usize];
            legs[i] = Some(WalkLeg {
                body,
                thigh,
                shin,
                foot,
                rest,
                floor: floor.unwrap_or(rest.y),
                phase,
                stance,
                span: stance / (0.9 * rig.stride.max(0.1) * cadence),
                clearance,
                bend,
            });
        }
    };
    match rig.plan {
        Plan::Biped => {
            let gait = travel_gait(rig);
            for (i, (leg, shin, foot)) in BIPED_LEGS.into_iter().enumerate() {
                let drag = rig.style == Style::Zombie && i == 1;
                add(
                    i,
                    J::Hips,
                    leg,
                    shin,
                    foot,
                    a.walk * gait.cadence / TAU + i as f32 * 0.5,
                    gait.stance + if drag { 0.06 } else { 0.0 },
                    gait.cadence,
                    if drag { 0.018 } else { gait.clearance },
                    1.0,
                    None,
                );
            }
        }
        Plan::Bird => {
            for (i, (leg, shin, foot)) in BIPED_LEGS.into_iter().enumerate() {
                add(
                    i,
                    J::Body,
                    leg,
                    shin,
                    foot,
                    a.walk * BIRD_GAIT_CADENCE / TAU + i as f32 * 0.5,
                    0.6,
                    BIRD_GAIT_CADENCE,
                    0.1,
                    1.0,
                    Some(BirdBody::ANKLE_HEIGHT + 0.002),
                );
            }
        }
        Plan::Quadruped | Plan::Centaur => {
            let (trot, clearance) = quadruped_step(rig, a.speed);
            let cadence = quadruped_cadence(rig.style);
            for (i, (leg, shin, foot, offset)) in [
                (J::FL, J::FLs, J::HoofFL, 0.0),
                (J::FR, J::FRs, J::HoofFR, 0.5),
                (J::BL, J::BLs, J::HoofBL, 0.25 + 0.25 * trot),
                (J::BR, J::BRs, J::HoofBR, -0.25 + 0.25 * trot),
            ]
            .into_iter()
            .enumerate()
            {
                add(
                    i,
                    J::Body,
                    leg,
                    shin,
                    foot,
                    a.walk * cadence / TAU + offset,
                    0.69 - 0.12 * trot,
                    cadence,
                    clearance,
                    rig.support_bend(shin, foot, if i < 2 { 1.0 } else { -1.0 }),
                    Some(rig.ankle_floor),
                );
            }
        }
        _ => {}
    }
    if rig.plan == Plan::Biped
        && !matches!(rig.style, Style::Zombie | Style::Guardian | Style::Yeti)
        && a.carriage != WalkingCarriage::Native
    {
        // Explicit profiles guide future landings; already planted feet keep
        // their world-space ownership. Native retains the historical path.
        let narrowing = carriage::resolve(rig, a.carriage).narrowing * ease(a.speed * 4.0);
        for leg in legs.iter_mut().flatten() {
            leg.rest.x *= 1.0 - narrowing;
        }
    }
    legs
}

fn heading_between(from: f32, to: f32, weight: f32) -> f32 {
    from + ((to - from + PI).rem_euclid(TAU) - PI) * weight
}

fn walk_hip(p: &Pose, rig: &Rig, leg: WalkLeg) -> Vec3 {
    p.rot[J::Lift as usize]
        * (rig.rest[leg.body as usize]
            + p.off[leg.body as usize]
            + p.rot[leg.body as usize] * (rig.rest[leg.thigh as usize] + p.off[leg.thigh as usize]))
        + p.off[J::Lift as usize]
}

fn posed_ankle(p: &Pose, rig: &Rig, leg: WalkLeg) -> Vec3 {
    let thigh = p.rot[J::Lift as usize] * p.rot[leg.body as usize] * p.rot[leg.thigh as usize];
    walk_hip(p, rig, leg)
        + thigh
            * (rig.rest[leg.shin as usize]
                + p.off[leg.shin as usize]
                + p.rot[leg.shin as usize]
                    * (rig.rest[leg.foot as usize] + p.off[leg.foot as usize]))
}

const ACTION_SUPPORT_IN: f32 = 0.08;
const ACTION_SUPPORT_OUT: f32 = 0.92;
const STRIKE_ENTRY_RELEASE_SECS: f32 = 0.16;

fn strike_entry_release(elapsed: f32, planted: bool) -> f32 {
    // Let the free foot reach the action path first. Delay the old stance
    // crossover a little, but retain an interior sample even at 50 ms.
    let (start, end) = if planted {
        (0.015, STRIKE_ENTRY_RELEASE_SECS)
    } else {
        (0.0, 0.115)
    };
    ease((elapsed - start) / (end - start))
}

fn strike_entry_support(rig: &Rig) -> Option<StrikeEntrySupport> {
    let two_feet = [J::FootL, J::FootR]
        .into_iter()
        .all(|foot| rig.joint(foot).is_some());
    match rig.plan {
        Plan::Biped if !rig.style.trailing_ghost() && two_feet => Some(StrikeEntrySupport::Biped),
        Plan::Bird if !rig.style.flies() && two_feet => Some(StrikeEntrySupport::Bird),
        Plan::Quadruped | Plan::Centaur if four_foot_support(rig) => {
            Some(StrikeEntrySupport::FourFoot)
        }
        _ => None,
    }
}

fn strike_entry_from_walk(p: &Pose, rig: &Rig, a: &Anim) -> Option<StrikeEntry> {
    let support = strike_entry_support(rig)?;
    let settle = a.contacts.settle;
    if a.action.is_some()
        || a.contacts.blend != 1.0
        || a.hurt.is_some_and(|t| t >= 0.)
        || a.dodge.is_some_and(|t| t >= 0.)
        || a.fallen > 0.0
    {
        return None;
    }
    let lift = rig.joint(J::Lift)?;
    if a.contacts.rig != Some(lift) {
        return None;
    }
    let legs = walk_legs(rig, a);
    let count = legs.iter().flatten().count();
    let facing = Quat::from_rotation_y(a.yaw);
    let snapshot = |i: usize| {
        let (leg, contact) = (legs[i]?, a.contacts.feet[i]?);
        let chain = sole_parent(p, leg.body, leg.thigh, leg.shin);
        let ankle = a.last + facing * posed_ankle(p, rig, leg) * rig.scale;
        // The swing clock can cross its boundary before the rendered ankle
        // has actually left its world contact. Treat that still-supported
        // pose like the planted handoff, rather than yanking it into the
        // quicker swing release. Account for the millimetre-scale IK margin.
        const ANCHOR_TOLERANCE: f32 = 0.005;
        // During braking the stored world point may itself be an airborne
        // settling start, not a ground anchor. Its order and progress own
        // the handoff instead of this walking-only contact witness.
        let at_anchor = settle.is_none()
            && ankle.distance_squared(contact.world) <= (ANCHOR_TOLERANCE * rig.scale).powi(2);
        let planted = at_anchor
            || settle.map_or_else(
                || contact.phase.rem_euclid(1.0) < leg.stance,
                |elapsed| {
                    // When braking, a foot has either landed or is still waiting
                    // for its turn to settle. The last walking phase is stale.
                    contact.settled || settle_progress(contact, elapsed, count) <= 0.0
                },
            );
        Some(StrikeEntryFoot {
            // Save the actual presented swing pose, not its last ground anchor.
            ankle,
            sole: facing * chain * p.rot[leg.foot as usize],
            planted,
        })
    };
    let feet = [snapshot(0)?, snapshot(1)?];
    let rear_feet = if support == StrikeEntrySupport::FourFoot {
        Some([snapshot(2)?, snapshot(3)?])
    } else {
        None
    };
    feet.iter()
        .chain(rear_feet.iter().flatten())
        .any(|foot| foot.planted)
        .then_some(StrikeEntry {
            rig: lift,
            time: a.time,
            root: a.last,
            support,
            feet,
            rear_feet,
        })
}

fn valid_strike_entry(rig: &Rig, a: &Anim, phase: f32) -> bool {
    a.strike_entry.is_some_and(|transfer| {
        let elapsed = phase * transfer.action.duration();
        let since_cue = a.time - transfer.cue_time;
        let moved = a.last - transfer.seed.root;
        (0.0..STRIKE_ENTRY_RELEASE_SECS).contains(&elapsed)
            && a.action.is_some_and(|(action, _)| action == transfer.action)
            && strike_entry_support(rig) == Some(transfer.seed.support)
            && transfer.action.uses_ground_contact_handoff()
            && rig.joint(J::Lift) == Some(transfer.seed.rig)
            // The cue may be applied after this presentation step. The
            // phase owns easing; the clock only rejects a pinned stale cue.
            && (0.0..=STRIKE_ENTRY_RELEASE_SECS + 0.05).contains(&since_cue)
            && moved.y.abs() <= 0.001
            && moved.with_y(0.0).length_squared() <= 0.25
            && a.hurt.is_none_or(|t| t < 0.)
            && a.dodge.is_none_or(|t| t < 0.)
            && a.fallen == 0.0
    })
}

fn sole_parent(p: &Pose, body: J, thigh: J, shin: J) -> Quat {
    p.rot[J::Lift as usize] * p.rot[body as usize] * p.rot[thigh as usize] * p.rot[shin as usize]
}

/// Hand off the solved feet, not live walking. The ordinary action still
/// owns the destinations and their clearance; only the initial world-pose
/// contribution has a longer release, converging before impact.
fn strike_entry_contacts(
    p: &mut Pose,
    rig: &Rig,
    a: &Anim,
    seed: StrikeEntry,
    planned: &[Vec3; 2],
    elapsed: f32,
) {
    let facing = Quat::from_rotation_y(a.yaw).inverse();
    let legs = walk_legs(rig, a);
    let releases = seed
        .feet
        .map(|foot| strike_entry_release(elapsed, foot.planted));
    let mut contacts = *planned;
    for (i, foot) in seed.feet.into_iter().enumerate() {
        let carried = facing * (foot.ankle - a.last) / rig.scale;
        let carried = if foot.planted {
            legs[i].map_or(carried, |leg| reachable_walk_contact(p, rig, leg, carried))
        } else {
            carried
        };
        contacts[i] = carried.lerp(planned[i], releases[i]);
    }
    fit_biped_support(p, rig, &contacts, 1.0);
    solve_biped_contacts(p, rig, &contacts, 1.0);
    for (i, (leg, shin, foot)) in BIPED_LEGS.into_iter().enumerate() {
        let parent = sole_parent(p, J::Hips, leg, shin);
        let carried = parent.inverse() * facing * seed.feet[i].sole;
        p.rot[foot as usize] = carried.slerp(p.rot[foot as usize], releases[i]);
    }
}

/// Grounded birds and four-foot bodies retain their authored action contacts.
/// Only their starting positions come from the solved walk.
fn beast_strike_entry_contacts(
    p: &mut Pose,
    rig: &Rig,
    a: &Anim,
    transfer: StrikeEntryTransfer,
    phase: f32,
) {
    let seed = transfer.seed;
    let elapsed = phase * transfer.action.duration();
    let facing = Quat::from_rotation_y(a.yaw).inverse();
    let feet = seed
        .feet
        .into_iter()
        .chain(seed.rear_feet.into_iter().flatten());
    for (leg, foot) in walk_legs(rig, a).into_iter().zip(feet) {
        let Some(leg) = leg else { continue };
        let release = strike_entry_release(elapsed, foot.planted);
        if release >= 1.0 {
            continue;
        }
        let carried = facing * (foot.ankle - a.last) / rig.scale;
        let target = carried.lerp(posed_ankle(p, rig, leg), release);
        let planned_sole = sole_parent(p, leg.body, leg.thigh, leg.shin) * p.rot[leg.foot as usize];
        beast_limb(
            p,
            leg.thigh,
            leg.shin,
            leg.foot,
            rig.rest[leg.body as usize],
            rig.rest[leg.thigh as usize],
            rig.rest[leg.shin as usize],
            rig.rest[leg.foot as usize],
            target,
            leg.bend,
            1.0,
        );
        let parent = sole_parent(p, leg.body, leg.thigh, leg.shin);
        let sole = parent.inverse() * facing * foot.sole;
        let planned = if seed.rear_feet.is_some() {
            parent.inverse() * planned_sole
        } else {
            p.rot[leg.foot as usize]
        };
        p.rot[leg.foot as usize] = sole.slerp(planned, release);
    }
}

/// Support holds a world point. Swing releases it along a clear arc and
/// approaches the next landing with the nominal backwards contact velocity.
fn walking_target(a: &Anim, leg: WalkLeg, foot: WalkFoot, scale: f32) -> (Vec3, f32) {
    let facing = Quat::from_rotation_y(a.yaw);
    let from = facing.inverse() * (foot.world - a.last) / scale;
    let phase = leg.phase.rem_euclid(1.0);
    if phase < leg.stance {
        return (from, foot.yaw);
    }
    let cycle = leg.phase.floor();
    let start = foot.lifted.max(cycle + leg.stance).min(leg.phase);
    let duration = (cycle + 1.0 - start).max(0.001);
    let t = ((leg.phase - start) / duration).clamp(0.0, 1.0);
    let stride = walk_stride(a.speed);
    let to = leg.rest.with_y(leg.floor) + Vec3::Z * (leg.span * stride * 0.5);
    let mut target = from.lerp(to, ease(t));
    target.y += leg.clearance * stride * (PI * t).sin().powi(2);
    target.z -= leg.span * stride * duration / leg.stance * t * t * (1.0 - t) * (1.0 - 2.0 * t);
    (target, heading_between(foot.yaw, a.yaw, ease(t)))
}

fn settle_progress(foot: WalkFoot, elapsed: f32, count: usize) -> f32 {
    let duration = if count == 2 { 0.16 } else { 0.12 };
    ((elapsed - f32::from(foot.settle_order) * duration) / duration).clamp(0.0, 1.0)
}

fn settling_target(
    a: &Anim,
    leg: WalkLeg,
    foot: WalkFoot,
    elapsed: f32,
    count: usize,
    scale: f32,
) -> (Vec3, f32) {
    let from = Quat::from_rotation_y(-a.yaw) * (foot.world - a.last) / scale;
    if foot.settled {
        return (from, foot.yaw);
    }
    let t = settle_progress(foot, elapsed, count);
    let to = leg.rest.with_y(leg.floor);
    let mut target = from.lerp(to, ease(t));
    let pickup = (from - to).with_y(0.0).length().min(leg.clearance * 0.6);
    target.y += pickup * (PI * t).sin().powi(2);
    (target, heading_between(foot.yaw, a.yaw, ease(t)))
}

/// Confine a contact before IK, retaining its floor height. Extreme turns may
/// yield a little instead of crossing legs, stretching, or retaining a far anchor.
fn reachable_walk_contact(p: &Pose, rig: &Rig, leg: WalkLeg, mut target: Vec3) -> Vec3 {
    let hip = walk_hip(p, rig, leg);
    let upper = rig.rest[leg.shin as usize].length();
    let reach = upper + rig.rest[leg.foot as usize].length() - 0.002;
    target.x = target
        .x
        .clamp(leg.rest.x - upper * 0.32, leg.rest.x + upper * 0.32);
    let across = (target - hip).with_y(0.0);
    let radius = (reach * reach - (target.y - hip.y).powi(2)).max(0.0).sqrt();
    if across.length_squared() > radius * radius {
        let bounded = hip + across.normalize_or(Vec3::Z) * radius;
        target.x = bounded.x;
        target.z = bounded.z;
    }
    target
}

const BIRD_GAIT_CADENCE: f32 = 1.6;

/// The alternating two-foot gait can restart a whole swing while retaining
/// its other contact. Four-foot gaits have independent phase offsets and
/// require their own multi-support synchronization rather than this rule.
fn two_foot_recovery_cadence(rig: &Rig) -> Option<f32> {
    match strike_entry_support(rig)? {
        StrikeEntrySupport::Biped => Some(travel_gait(rig).cadence),
        StrikeEntrySupport::Bird => Some(BIRD_GAIT_CADENCE),
        StrikeEntrySupport::FourFoot => None,
    }
}

/// On action recovery, the displayed foot locations are the initial world
/// contacts. A procedural gait pose has no authority to replace them. The
/// walk owns the legs immediately; the upper-body cue can finish independently.
fn seed_recovery_walk(
    rig: &Rig,
    a: &mut Anim,
    previous_root: Vec3,
    moved: Vec3,
    joints: &Query<&mut Transform, Without<Rig>>,
) {
    let Some(support) = strike_entry_support(rig) else {
        return;
    };
    let cadence = match support {
        StrikeEntrySupport::Biped => travel_gait(rig).cadence,
        StrikeEntrySupport::Bird => BIRD_GAIT_CADENCE,
        StrikeEntrySupport::FourFoot => quadruped_cadence(rig.style),
    };
    let legs = walk_legs(rig, a);
    let Some(old) = transition::presented_pose(
        rig,
        a.yaw,
        joints,
        std::iter::once(J::Lift).chain(
            legs.into_iter()
                .flatten()
                .flat_map(|leg| [leg.body, leg.thigh, leg.shin, leg.foot]),
        ),
    ) else {
        return;
    };
    let facing = Quat::from_rotation_y(a.yaw);
    let ankles = legs.map(|leg| leg.map(|leg| posed_ankle(&old, rig, leg)));
    let phase = a.walk * cadence / TAU;
    // Resume on the foot that is already free, or bring the trailing
    // foot forward if they are near the floor. Existing two-foot
    // selection retains its height tolerance and tie-breaking.
    let (start, two_foot_swing) = if let [Some(left), Some(right), None, None] = legs {
        let ankles = [ankles[0].unwrap(), ankles[1].unwrap()];
        let height = [ankles[0].y - left.floor, ankles[1].y - right.floor];
        let swing = if (height[0] - height[1]).abs() > 0.02 {
            usize::from(height[1] > height[0])
        } else {
            usize::from((facing * (ankles[1] - ankles[0])).dot(moved) < 0.0)
        };
        (
            [left, right][swing].stance - swing as f32 * 0.5,
            Some(swing),
        )
    } else {
        // A four-foot gait supplies its actual offsets and stance spans.
        // Restart a whole swing at the highest free/trailing support,
        // without inventing a biped phase for the other three feet.
        let direction = moved.normalize_or_zero();
        let Some((leg, _)) = legs
            .into_iter()
            .zip(ankles)
            .filter_map(|(leg, ankle)| Some((leg?, ankle?)))
            .max_by(|(a, p), (b, q)| {
                let score = |leg: &WalkLeg, ankle: &Vec3| {
                    (ankle.y - leg.floor).max(0.0)
                        - 0.05 * (facing * (*ankle - leg.rest)).dot(direction)
                };
                score(a, p).total_cmp(&score(b, q))
            })
        else {
            return;
        };
        (leg.stance - (leg.phase - phase), None)
    };
    a.walk = (start + (phase - start).round()) * TAU / cadence;
    let legs = walk_legs(rig, a);
    for (i, (leg, ankle)) in legs.into_iter().zip(ankles).enumerate() {
        let (Some(leg), Some(mut ankle)) = (leg, ankle) else {
            continue;
        };
        // A swing starts at its actual height. A new ground contact lands
        // at the authored floor rather than retaining an airborne anchor.
        if two_foot_swing.map_or(leg.phase.rem_euclid(1.0) < leg.stance - 1.0e-5, |swing| {
            i != swing
        }) {
            ankle.y = leg.floor;
        }
        a.contacts.feet[i] = Some(WalkFoot {
            world: previous_root + facing * ankle * rig.scale,
            yaw: a.yaw,
            phase: leg.phase,
            lifted: leg.phase,
            settle_order: 0,
            settled: false,
        });
    }
    a.contacts.rig = rig.joint(J::Lift);
    a.contacts.support = strike_entry_support(rig);
    a.contacts.blend = 1.0;
}

fn grounded_world_walk(p: &mut Pose, rig: &Rig, a: &mut Anim, dt: f32, moving: bool) {
    let mut legs = walk_legs(rig, a);
    if a.contacts.settle.is_none() {
        // Changing the equine walk/trot offset during braking may otherwise
        // run a hind foot's phase backwards across a touchdown.
        for (leg, foot) in legs.iter_mut().zip(a.contacts.feet) {
            if let (Some(leg), Some(foot)) = (leg, foot) {
                leg.phase = leg.phase.max(foot.phase);
            }
        }
    }
    let count = legs.iter().flatten().count();
    if count == 0 {
        a.contacts = WalkContacts::default();
        return;
    }
    let facing = Quat::from_rotation_y(a.yaw);
    let scale = rig.scale.max(0.2);
    let seeded = a.contacts.rig.is_some();
    if moving && (!seeded || a.contacts.settle.is_some()) {
        for (i, leg) in legs
            .into_iter()
            .enumerate()
            .filter_map(|(i, leg)| leg.map(|leg| (i, leg)))
        {
            let (at, yaw) = if let (Some(t), Some(foot)) = (a.contacts.settle, a.contacts.feet[i]) {
                settling_target(a, leg, foot, t, count, scale)
            } else {
                (posed_ankle(p, rig, leg).with_y(leg.floor), a.yaw)
            };
            a.contacts.feet[i] = Some(WalkFoot {
                world: a.last + facing * at * scale,
                yaw,
                phase: leg.phase,
                lifted: leg.phase,
                settle_order: 0,
                settled: false,
            });
        }
        a.contacts.rig = rig.joint(J::Lift);
        a.contacts.support = strike_entry_support(rig);
        a.contacts.settle = None;
    } else if !moving && a.contacts.settle.is_none() {
        for (i, leg) in legs
            .into_iter()
            .enumerate()
            .filter_map(|(i, leg)| leg.map(|leg| (i, leg)))
        {
            if let Some(mut foot) = a.contacts.feet[i] {
                let (at, yaw) = walking_target(a, leg, foot, scale);
                foot.world = a.last + facing * at * scale;
                foot.yaw = yaw;
                // Land the feet already in swing before moving any support.
                let airborne = leg.phase.rem_euclid(1.0) >= leg.stance;
                foot.settle_order = legs
                    .iter()
                    .enumerate()
                    .filter(|(j, other)| {
                        other.is_some_and(|other| {
                            let other_airborne = other.phase.rem_euclid(1.0) >= other.stance;
                            (other_airborne && !airborne) || (other_airborne == airborne && *j < i)
                        })
                    })
                    .count() as u8;
                foot.settled = false;
                a.contacts.feet[i] = Some(foot);
            }
        }
        a.contacts.settle = Some(0.0);
    }
    if moving {
        a.contacts.blend = (a.contacts.blend + dt / 0.12).min(1.0);
    } else if let Some(t) = a.contacts.settle.as_mut() {
        *t += dt;
        let end = if count == 2 { 0.32 } else { 0.48 };
        if *t > end {
            a.contacts.blend = (a.contacts.blend - dt / 0.14).max(0.0);
        }
    }
    let weight = ease(a.contacts.blend);
    if weight == 0.0 {
        a.contacts = WalkContacts::default();
        return;
    }
    let stride = walk_stride(a.speed);
    let procedural = ease(a.speed * 4.0);
    match rig.plan {
        Plan::Biped => p.off[J::Lift as usize].y -= travel_gait(rig).crouch * stride * weight,
        Plan::Bird => p.off[J::Lift as usize].y -= 0.09 * (stride - procedural) * weight,
        _ => p.off[J::Lift as usize].y -= 0.113 * rig.legs * (stride - procedural) * weight,
    }
    let mut targets = [Vec3::ZERO; 4];
    let mut headings = [a.yaw; 4];
    for (i, leg) in legs
        .into_iter()
        .enumerate()
        .filter_map(|(i, leg)| leg.map(|leg| (i, leg)))
    {
        let Some(mut foot) = a.contacts.feet[i] else {
            continue;
        };
        if a.contacts.settle.is_none() {
            let crossed = leg.phase.floor() != foot.phase.floor();
            if leg.phase.rem_euclid(1.0) < leg.stance {
                if crossed || foot.phase.rem_euclid(1.0) >= leg.stance {
                    let phase = leg.phase.rem_euclid(1.0);
                    let at = leg.rest.with_y(leg.floor)
                        + Vec3::Z * (leg.span * stride * (0.5 - phase / leg.stance));
                    foot.world = a.last + facing * at * scale;
                    foot.yaw = a.yaw;
                }
            } else if crossed || foot.phase.rem_euclid(1.0) < leg.stance {
                foot.lifted = leg.phase.floor() + leg.stance;
            }
        }
        let (target, yaw) = if let Some(t) = a.contacts.settle {
            settling_target(a, leg, foot, t, count, scale)
        } else {
            walking_target(a, leg, foot, scale)
        };
        targets[i] = target;
        headings[i] = a.yaw + ((yaw - a.yaw + PI).rem_euclid(TAU) - PI).clamp(-0.85, 0.85);
        if let Some(t) = a.contacts.settle {
            if !foot.settled && settle_progress(foot, t, count) >= 1.0 {
                foot.world = a.last + facing * target * scale;
                foot.yaw = headings[i];
                foot.settled = true;
            }
        }
        foot.phase = leg.phase;
        a.contacts.feet[i] = Some(foot);
    }
    if rig.plan == Plan::Biped {
        // Bound a displaced anchor before fitting the pelvis. A tight turn
        // must not demand a deep squat merely to retain an unreachable point.
        for i in 0..2 {
            if let Some(leg) = legs[i] {
                targets[i] = reachable_walk_contact(p, rig, leg, targets[i]);
            }
        }
        fit_biped_support(p, rig, &[targets[0], targets[1]], weight);
    }
    for (i, leg) in legs
        .into_iter()
        .enumerate()
        .filter_map(|(i, leg)| leg.map(|leg| (i, leg)))
    {
        let target = reachable_walk_contact(p, rig, leg, targets[i]);
        let planted = a.contacts.settle.is_none() && leg.phase.rem_euclid(1.0) < leg.stance;
        if planted || a.contacts.feet[i].is_some_and(|foot| foot.settled) {
            if let Some(foot) = a.contacts.feet[i].as_mut() {
                foot.world = a.last + facing * target * scale;
                foot.yaw = headings[i];
            }
        }
        if rig.plan == Plan::Biped {
            targets[i] = target;
        } else {
            beast_limb(
                p,
                leg.thigh,
                leg.shin,
                leg.foot,
                rig.rest[leg.body as usize],
                rig.rest[leg.thigh as usize],
                rig.rest[leg.shin as usize],
                rig.rest[leg.foot as usize],
                target,
                leg.bend,
                weight,
            );
        }
    }
    if rig.plan == Plan::Biped {
        solve_biped_contacts(p, rig, &[targets[0], targets[1]], weight);
    }
    for (i, leg) in legs
        .into_iter()
        .enumerate()
        .filter_map(|(i, leg)| leg.map(|leg| (i, leg)))
    {
        p.r(
            leg.foot,
            Quat::from_rotation_y((headings[i] - a.yaw) * weight),
        );
    }
}

fn solve_biped_contacts(p: &mut Pose, rig: &Rig, contacts: &[Vec3; 2], blend: f32) {
    solve_legs(p, rig, contacts, blend, 0.001);
}

fn solve_legs(p: &mut Pose, rig: &Rig, contacts: &[Vec3; 2], blend: f32, margin: f32) {
    for (i, (leg, shin, foot)) in BIPED_LEGS.into_iter().enumerate() {
        if rig.joint(foot).is_none() {
            continue;
        }
        let rest_hip = rig.rest[J::Hips as usize];
        let rest_leg = rig.rest[leg as usize];
        let upper = rig.rest[shin as usize].length();
        let lower = rig.rest[foot as usize].length();
        let root = p.rot[J::Lift as usize];
        let hips = p.rot[J::Hips as usize];
        let target = hips.inverse()
            * (root.inverse() * (contacts[i] - p.off[J::Lift as usize])
                - rest_hip
                - p.off[J::Hips as usize])
            - rest_leg
            - p.off[leg as usize];
        let distance = target
            .length()
            .clamp((upper - lower).abs() + 0.001, upper + lower - margin);
        let direction = target.normalize_or(Vec3::NEG_Y);
        let along = (upper * upper - lower * lower + distance * distance) / (2.0 * distance);
        let bend = (upper * upper - along * along).max(0.0).sqrt();
        let forward = (Vec3::Z - direction * direction.dot(Vec3::Z)).normalize_or(Vec3::X);
        let knee = direction * along + forward * bend;
        let thigh = Quat::from_rotation_arc(Vec3::NEG_Y, knee.normalize_or(Vec3::NEG_Y));
        let calf = Quat::from_rotation_arc(
            Vec3::NEG_Y,
            (direction * distance - knee).normalize_or(Vec3::NEG_Y),
        );
        // Fade right to zero so both travel and actions can give the individual
        // idle pose back without snapping a knee at a speed/timer threshold.
        if blend == 1.0 {
            // Full support is the common case for a standing or walking actor.
            p.rot[leg as usize] = thigh;
            p.rot[shin as usize] = thigh.inverse() * calf;
            p.rot[foot as usize] = (root * hips * calf).inverse();
        } else {
            p.rot[leg as usize] = p.rot[leg as usize].slerp(thigh, blend);
            p.rot[shin as usize] = p.rot[shin as usize].slerp(thigh.inverse() * calf, blend);
            let actual = root * hips * p.rot[leg as usize] * p.rot[shin as usize];
            p.rot[foot as usize] = p.rot[foot as usize].slerp(actual.inverse(), blend);
        }
    }
}

/// Keep both requested contacts reachable before solving the legs. A visual
/// forward drive can otherwise put the rear ankle outside the leg's sphere,
/// and clamping the IK alone would leave its sole floating above the floor.
fn fit_biped_support(p: &mut Pose, rig: &Rig, contacts: &[Vec3; 2], weight: f32) {
    let root = p.rot[J::Lift as usize];
    let hips = p.rot[J::Hips as usize];
    let mut drop = 0.0f32;
    for (i, (leg, shin, foot)) in BIPED_LEGS.into_iter().enumerate() {
        if rig.joint(foot).is_none() {
            continue;
        }
        let at = root
            * (rig.rest[J::Hips as usize]
                + p.off[J::Hips as usize]
                + hips * (rig.rest[leg as usize] + p.off[leg as usize]))
            + p.off[J::Lift as usize];
        let reach = rig.rest[shin as usize].length() + rig.rest[foot as usize].length() - 0.006;
        let across = (contacts[i] - at).with_y(0.0).length_squared();
        let height = (reach * reach - across).max(0.0).sqrt();
        drop = drop.max(at.y - contacts[i].y - height);
    }
    p.off[J::Lift as usize].y -= drop * weight;
    if rig.robe.is_some() {
        limit_caster_support(p, rig, contacts);
    }
}

/// Retain the caster's conservative floor-length rest-hem support limit.
/// Account for the whole hip chain, then shorten only an unreachable body
/// drive. Articulated cloth follows the resulting final pose independently.
fn limit_caster_support(p: &mut Pose, rig: &Rig, contacts: &[Vec3; 2]) {
    let root = p.rot[J::Lift as usize];
    let hips = p.rot[J::Hips as usize];
    let up = (root * hips).inverse() * Vec3::Y;
    let body = rig.humanoid.expect("biped support has resolved anatomy");
    let build = body.build;
    let hip_width = body.build * body.hips_width;
    let flare = 0.208 + 0.84 * 0.045;
    let hem_x = (flare * hip_width + 0.009) * HIP_SCALE.x;
    let hem_z = (flare * 0.74 * build + 0.009) * HIP_SCALE.z;
    let origin =
        root * (rig.rest[J::Hips as usize] + p.off[J::Hips as usize]) + p.off[J::Lift as usize];
    let hem_y = origin.y - 0.84 * up.y - hem_x * up.x.abs() - hem_z * up.z.abs();
    let raise = (0.025 - hem_y).max(0.0);
    if raise == 0.0 {
        return;
    }
    p.off[J::Lift as usize].y += raise;
    let mut near = f32::NEG_INFINITY;
    let mut far = f32::INFINITY;
    for (i, (leg, shin, foot)) in BIPED_LEGS.into_iter().enumerate() {
        let at = root
            * (rig.rest[J::Hips as usize]
                + p.off[J::Hips as usize]
                + hips * (rig.rest[leg as usize] + p.off[leg as usize]))
            + p.off[J::Lift as usize];
        let reach = rig.rest[shin as usize].length() + rig.rest[foot as usize].length() - 0.006;
        let across = (at.x - contacts[i].x).powi(2) + (at.y - contacts[i].y).powi(2);
        let span = (reach * reach - across).max(0.0).sqrt();
        let center = contacts[i].z - (at.z - p.off[J::Lift as usize].z);
        near = near.max(center - span);
        far = far.min(center + span);
    }
    if near <= far {
        p.off[J::Lift as usize].z = p.off[J::Lift as usize].z.clamp(near, far);
    }
}

const HERO_STRIKE_LEAD_RETURN: (f32, f32) = (0.715, 0.895);
const HERO_STRIKE_REAR_PICKUP: f32 = 0.92;

/// A lead step has an explicit landing and a separate recovery pickup. Its
/// planted middle never follows the moving pelvis, and it returns exactly home.
fn action_step(t: f32, m: Move, staged_recovery: bool) -> (f32, f32) {
    let impact = m.impact();
    let land = (impact - 0.08).max(0.14);
    // Let the lead foot follow the recovering hips. Land while support
    // is still at full weight so the final knee bend can unwind separately.
    let (recover, end) = match m {
        Move::Strike if staged_recovery => HERO_STRIKE_LEAD_RETURN,
        Move::Heavy => (0.70, ACTION_SUPPORT_OUT),
        Move::Thrust | Move::Bash | Move::Shove | Move::Hook | Move::Touch(_) => {
            (0.60, ACTION_SUPPORT_OUT)
        }
        _ => ((impact + 0.38).clamp(0.78, 0.86), 0.985),
    };
    contact_step(t, 0.035, land, recover, end)
}

fn hero_strike_rear_phase(t: f32) -> Option<f32> {
    (HERO_STRIKE_REAR_PICKUP..1.0)
        .contains(&t)
        .then(|| (t - HERO_STRIKE_REAR_PICKUP) / (1.0 - HERO_STRIKE_REAR_PICKUP))
}

fn hero_strike_rear_lift(phase: f32) -> f32 {
    // A short relief arc over the existing horizontal return.
    0.065 * (PI * phase).sin().powi(2)
}

fn level_strike_rear_sole(p: &mut Pose, phase: f32) {
    let (leg, shin, foot) = BIPED_LEGS[1];
    // Use the same solved-chain counter-rotation as grounded support. Keep
    // the sole level through the middle of pickup, then ease back to the
    // authored free pose instead of letting the blend tip the toes down.
    let chain = p.rot[J::Lift as usize]
        * p.rot[J::Hips as usize]
        * p.rot[leg as usize]
        * p.rot[shin as usize];
    let level = envelope(phase, 0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0);
    p.rot[foot as usize] = p.rot[foot as usize].slerp(chain.inverse(), level);
}

fn contact_step(t: f32, start: f32, land: f32, recover: f32, end: f32) -> (f32, f32) {
    if t < start || t >= end {
        (0.0, 0.0)
    } else if t < land {
        let phase = (t - start) / (land - start);
        (ease(phase), (PI * phase).sin().powi(2))
    } else if t < recover {
        (1.0, 0.0)
    } else {
        let phase = (t - recover) / (end - recover);
        (1.0 - ease(phase), (PI * phase).sin().powi(2))
    }
}

/// Downward extent of the existing terminal foot after a toe-down turn.
/// The ellipse support formula bounds its sampled blobs; the stone foot uses
/// its box envelope. This includes the mesh-only 1.22 toe/sole depth scale.
fn biped_foot_depth(rig: &Rig, angle: f32) -> f32 {
    let (s, c) = angle.sin_cos();
    if rig.style == Style::Guardian {
        return 0.075 * c + 0.21 * FOOT_SCALE.z * s;
    }
    let body = rig.humanoid.expect("biped support has resolved anatomy");
    let mut depth = body
        .feet
        .into_iter()
        .fold(f32::NEG_INFINITY, |depth, (center, radii)| {
            let z = center.z * FOOT_SCALE.z;
            let rz = radii.z * FOOT_SCALE.z;
            depth.max(-center.y * c + z * s + Vec2::new(radii.y * c, rz * s).length())
        });
    if rig.style == Style::Yeti {
        depth = depth
            .max(0.04 * c + 0.17 * FOOT_SCALE.z * s + 0.012 * FOOT_SCALE.z)
            .max(0.06 * c + 0.22 * FOOT_SCALE.z * s);
    }
    depth
}

/// Plant the front foot before carrying the rear ankle back, then reverse
/// that order to rise. At full depth the rear knee and tucked toe support the
/// body; a two-flat-sole solve alone would replace the kneel with a squat.
fn mend_contacts(p: &mut Pose, rig: &Rig, t: f32, weight: f32) -> ([Vec3; 2], f32) {
    let mut contacts = biped_rest_contacts(rig);
    let kneel = envelope(t, 0.0, 0.25, 0.8, 1.0);
    if rig.style == Style::Caster {
        // Upright channeling retains the caster's restrained lower-body pose.
        // The articulated garment then follows the final supported legs.
        p.off[J::Lift as usize].y =
            p.off[J::Lift as usize].y * (1.0 - weight) - 0.025 * kneel * weight;
        return (contacts, 0.0);
    }
    let build = rig
        .humanoid
        .expect("biped support has resolved anatomy")
        .build;
    let knee_height = match rig.style {
        Style::Guardian => 0.104,
        Style::Sentinel => (0.076 * build + 0.003).max(0.104),
        Style::Yeti => 0.08 * build + 0.003,
        _ => 0.076 * build + 0.003,
    };
    let upper = rig.rest[J::ShinR as usize].length();
    let lower = rig.rest[J::FootR as usize].length();
    let knee_z = -0.06f32;
    let tuck = 1.05;
    let neutral_depth = biped_foot_depth(rig, 0.0);
    let tucked_y = contacts[1].y + biped_foot_depth(rig, tuck) - neutral_depth + 0.003;
    let rear_z = knee_z
        - (lower * lower - (tucked_y - knee_height).powi(2))
            .max(0.0)
            .sqrt();
    let (front, front_lift) = contact_step(t, 0.015, 0.14, 0.9, 0.985);
    let (rear, rear_lift) = contact_step(t, 0.145, 0.25, 0.8, 0.9);
    let family = if rig.style == Style::Zombie { 0.8 } else { 1.0 };
    contacts[0] += Vec3::new(0.0, 0.045 * front_lift, 0.3 * family * front);
    contacts[1].z += rear_z * rear;
    let foot_angle = tuck * rear;
    contacts[1].y +=
        biped_foot_depth(rig, foot_angle) - neutral_depth + 0.003 * rear + 0.065 * rear_lift;

    // Keep the authored .4-unit descent, adapting its settled depth only for
    // the knee's actual mass. Remove residual travel roll while it bears weight.
    p.rot[J::Lift as usize] = p.rot[J::Lift as usize].slerp(Quat::IDENTITY, kneel * weight);
    let root = p.rot[J::Lift as usize];
    let hips = p.rot[J::Hips as usize];
    let rest_hip = rig.rest[J::Hips as usize] + rig.rest[J::LegR as usize];
    let at = root
        * (rig.rest[J::Hips as usize]
            + p.off[J::Hips as usize]
            + hips * (rig.rest[J::LegR as usize] + p.off[J::LegR as usize]))
        + p.off[J::Lift as usize];
    let across = (Vec3::new(contacts[1].x, knee_height, knee_z) - at)
        .with_y(0.0)
        .length_squared();
    let supported_hip = knee_height + (upper * upper - across).max(0.0).sqrt();
    let wanted = rest_hip.y + (supported_hip - rest_hip.y) * kneel;
    p.off[J::Lift as usize].y += (wanted - at.y) * weight;
    (contacts, foot_angle)
}

fn drain_reach(t: f32) -> f32 {
    envelope(t, 0.0, 0.3, 0.45, 0.6)
}

/// Relinquish a grounded two-foot attack's leg support only when
/// travel resumes. Stationary recovery retains its authored foot pickup;
/// a zero-time refresh must keep an already admitted walk's contacts.
fn recovery_walk_support(rig: &Rig, a: &Anim, moving: bool) -> bool {
    two_foot_recovery_cadence(rig).is_some()
        && (moving || a.contacts.rig.is_some())
        && a.action.is_some_and(|(action, phase)| {
            action.uses_ground_contact_handoff() && phase >= ACTION_SUPPORT_OUT
        })
}

/// A live step can overlap a cue whose beast recipe leaves foot
/// choreography to the ground solver. Stationary performances keep
/// their authored presentation, while contact memory carries a resumed
/// step through a stop or an explicit zero-time refresh.
fn beast_cue_walk_support(rig: &Rig, a: &Anim, moving: bool) -> bool {
    (moving || a.contacts.rig.is_some())
        && a.action.is_some_and(|(action, _)| {
            action.upper_body_stride_cue()
                || (rig.style.rogue_beast() && matches!(action, Move::Breath(_) | Move::Fear))
        })
        && matches!(
            strike_entry_support(rig),
            Some(StrikeEntrySupport::Bird | StrikeEntrySupport::FourFoot)
        )
}

fn uses_walk_support(rig: &Rig, a: &Anim) -> bool {
    match a.action {
        None => true,
        // The same actual support admission used by cue entry governs
        // the evaluated walk. Jump releases anchors during flight.
        Some((action, t)) => strike_entry_support(rig).is_some_and(|support| {
            action.retains_walk_at_entry(Some(support))
                && (action != Move::Jump || !(ACTION_SUPPORT_IN..JUMP_LANDING).contains(&t))
        }),
    }
}

/// Share the jump clock with the biped. The actual four ground supports
/// gather beneath the body, lift together, tuck during flight, and return
/// to their authored contact height before absorbing the landing.
fn grounded_quadruped_jump(p: &mut Pose, rig: &Rig, a: &Anim, t: f32) {
    let weight = envelope(t, 0.0, ACTION_SUPPORT_IN, ACTION_SUPPORT_OUT, 1.0);
    if weight == 0.0 {
        return;
    }
    let legs = walk_legs(rig, a);
    // Capture the locomotion pose before replacing the height and body pitch.
    // At the takeoff/landing boundary the same walk support ownership rule
    // as the biped releases/reseeds the world anchors.
    let incoming = legs.map(|leg| leg.map(|leg| posed_ankle(p, rig, leg)));
    let (gather, rise, tuck) = jump_profile(t);
    // Long fore/hind stance spans would pull the ankles sideways too
    // quickly at the instant of takeoff. Ease the fold independently of
    // the ballistic lift, retaining full tuck at the apex.
    let tuck = ease(tuck);
    let scale = rig.legs;
    let height = rise * scale;
    let pitch = 0.08 * gather - 0.12 * tuck;
    let lift = J::Lift as usize;
    p.off[lift].y += (height - 0.14 * gather * scale - p.off[lift].y) * weight * weight;
    let body = J::Body as usize;
    p.rot[body] = p.rot[body].slerp(bow(pitch), weight);
    p.r(J::Neck, bow(-pitch * 0.65 * weight));
    p.r(J::Tail, bow((0.12 * gather - 0.18 * tuck) * weight));
    if rig.plan == Plan::Centaur {
        // The rider stays upright over the horse's body. Keep the native
        // grip and arm carriage rather than borrowing a biped jump.
        p.r(J::Torso, bow(-pitch * 0.8 * weight));
        p.r(J::Head, bow(-pitch * 0.2 * weight));
    }
    rogue::beast_jump_wings(p, rig, tuck * weight);
    for (leg, incoming) in legs.into_iter().zip(incoming) {
        let (Some(leg), Some(incoming)) = (leg, incoming) else {
            continue;
        };
        // Tuck fore and hind paws toward their body centre, scaled by the
        // authored stance span, not by a horse-specific reach.
        let mut planned = leg.rest.with_y(leg.floor + height + 0.11 * tuck * scale);
        planned.z += (rig.rest[leg.body as usize].z - leg.rest.z) * (0.18 * tuck);
        let contact = reachable_walk_contact(p, rig, leg, incoming.lerp(planned, weight));
        beast_limb(
            p,
            leg.thigh,
            leg.shin,
            leg.foot,
            rig.rest[leg.body as usize],
            rig.rest[leg.thigh as usize],
            rig.rest[leg.shin as usize],
            rig.rest[leg.foot as usize],
            contact,
            leg.bend,
            weight,
        );
    }
}

fn grounded_jump(p: &mut Pose, rig: &Rig, t: f32, base_y: f32) {
    let weight = envelope(t, 0.0, ACTION_SUPPORT_IN, ACTION_SUPPORT_OUT, 1.0);
    p.posed_leg_support |= weight > 0.0;
    // The body drops into the crouch, springs and flies; the feet stay
    // planted until takeoff and tuck beneath it in the air.
    let (gather, rise, tuck) = jump_profile(t);
    let scale = rig.humanoid.map_or(1.0, |body| body.build);
    let standing_y = p.off[J::Lift as usize].y;
    p.off[J::Lift as usize].y = base_y + (rise - 0.16 * gather) * scale;
    let mut contacts = biped_rest_contacts(rig);
    for contact in &mut contacts {
        contact.y += (rise + 0.09 * tuck) * scale;
    }
    fit_biped_support(p, rig, &contacts, 1.0);
    // Compute the reachable target at full crouch, then blend the knees
    // from the incoming pose. Near a straight leg the height lost to a
    // bend is proportional to angle squared. A linear drop here would
    // drive the ankles through the floor during entry and recovery.
    solve_biped_contacts(p, rig, &contacts, weight);
    let lift = &mut p.off[J::Lift as usize].y;
    *lift = standing_y + (*lift - standing_y) * weight * weight;
    p.r(J::FootL, bow(-0.5 * tuck));
    p.r(J::FootR, bow(-0.5 * tuck));
}

fn grounded_action(p: &mut Pose, rig: &Rig, a: &Anim, m: Move, t: f32) {
    if m == Move::Jump {
        let base_y = p.off[J::Lift as usize].y;
        if a.speed > 0.0 && !(ACTION_SUPPORT_IN..=ACTION_SUPPORT_OUT).contains(&t) {
            grounded_walk(p, rig, a);
        }
        grounded_jump(p, rig, t, base_y);
        return;
    }
    let mut weight = envelope(t, 0.0, ACTION_SUPPORT_IN, ACTION_SUPPORT_OUT, 1.0);
    if m == Move::Drain && rig.style == Style::Wraith {
        // Support the forward reach, then let the legs return with the hips.
        // The draw uses only the upper body; re-solving neutral feet would
        // bend the knees forward through the hanging shroud.
        weight *= drain_reach(t);
    }
    if a.speed > 0.0 {
        grounded_walk(p, rig, a);
    }
    if matches!(m, Move::Projectile(_)) || (m == Move::Gaze && rig.style == Style::Medusa) {
        // Her gaze starts at the shoulders; nothing drives the pelvis.
        // Preserve the standing legs (or the last fading walk) instead of
        // solving her already planted ankles into a new knee bend.
        return;
    }
    // This path solves the grounded action's leg contacts. Cues that
    // preserve the standing or fading-walk pose return above instead.
    p.posed_leg_support |= weight > 0.0 || a.strike_entry.is_some();
    let walking = biped_walk_contacts(rig, a);
    if matches!(m, Move::Step | Move::Mend) {
        let (mut planned, foot_angle) = if m == Move::Mend {
            mend_contacts(p, rig, t, weight)
        } else {
            let mut contacts = biped_rest_contacts(rig);
            let (back, pickup) = contact_step(t, 0.035, 0.35, 0.72, 0.985);
            let hop = (PI * (t / 0.35).clamp(0.0, 1.0)).sin().max(0.0) * 0.05;
            contacts[0].y += hop;
            contacts[1] += Vec3::new(0.0, hop + 0.055 * pickup, -0.38 * back);
            (contacts, 0.0)
        };
        for i in 0..2 {
            planned[i] = walking[i].lerp(planned[i], weight);
        }
        fit_biped_support(p, rig, &planned, weight);
        solve_biped_contacts(p, rig, &planned, weight);
        p.r(J::FootR, bow(foot_angle * weight));
        return;
    }
    let (lead, stride): (usize, f32) = match m {
        Move::Strike => (0, 0.22),
        Move::Thrust => (0, 0.34),
        Move::Bash => (0, 0.32),
        Move::Shove => (0, 0.4),
        Move::Heavy => (0, 0.18),
        Move::Hook => (0, 0.14),
        Move::Touch(_) => (0, 0.25),
        Move::Bite(_) => (0, 0.2),
        Move::Combo(other) => (usize::from(other), 0.14),
        _ => (0, 0.0),
    };
    let mut planned = biped_rest_contacts(rig);
    // Stage only the Hero's normal strike. Finish the lead return after
    // impact, before allowing the rear foot to leave its support.
    let staged_recovery = m == Move::Strike && rig.style == Style::Hero;
    let (advance, pickup) = action_step(t, m, staged_recovery);
    let (leg, shin, foot) = BIPED_LEGS[lead];
    let length = rig.rest[shin as usize].length() + rig.rest[foot as usize].length();
    let family = if rig.style == Style::Zombie { 0.8 } else { 1.0 };
    let stride = (stride * family).min(length * 0.48);
    if stride > 0.0 {
        let clearance = if matches!(rig.style, Style::Guardian | Style::Zombie) {
            0.035
        } else {
            0.055
        };
        let side = rig.rest[leg as usize].x.signum();
        planned[lead] += Vec3::new(side * 0.016 * advance, clearance * pickup, stride * advance);
    }
    if let Some(transfer) = a.strike_entry {
        strike_entry_contacts(p, rig, a, transfer.seed, &planned, t * m.duration());
        return;
    }
    let mut contacts = [
        walking[0].lerp(planned[0], weight),
        walking[1].lerp(planned[1], weight),
    ];
    let rear_pickup = if staged_recovery {
        hero_strike_rear_phase(t)
    } else {
        None
    };
    if let Some(phase) = rear_pickup {
        contacts[1].y += hero_strike_rear_lift(phase);
    }
    fit_biped_support(p, rig, &contacts, weight);
    solve_biped_contacts(p, rig, &contacts, weight);
    if let Some(phase) = rear_pickup {
        level_strike_rear_sole(p, phase);
    }
}

/// Seconds without the player's touch before the cast starts to play.
pub const BORED_AFTER: f32 = 60.0;

/// Seconds since the player last touched keyboard or mouse.
#[derive(Resource, Default)]
pub struct Boredom(pub f32);

/// Where a creature is in its round of antics: how far into one (a weight
/// that ramps in and out), which gag, and its progress from 0 to 1.
fn antic(a: &Anim, rig: &Rig) -> (f32, u32, f32) {
    const PERIOD: f32 = 12.0;
    const START: f32 = 1.0;
    const END: f32 = 8.0;
    let local = match a.antic {
        Some(_) => a.time,
        None => a.time + a.seed * 3.7,
    };
    let t = local.rem_euclid(PERIOD);
    let round = (local / PERIOD).floor() as i64;
    let slots = if macarena::eligible(rig, a) { 4 } else { 3 };
    let gag = a
        .antic
        .unwrap_or((round + a.seed as i64).rem_euclid(slots) as u32);
    let w = ease((t - START) / 0.7) * ease((END - t) / 0.7);
    (w, gag, ((t - START) / (END - START)).clamp(0.0, 1.0))
}

/// A woman's flirt, over `progress` 0 to 1: a hip popped with her hand
/// on it while she twirls a lock of hair, a kiss blown to whoever is
/// watching, then a shimmy of the shoulders and a swish of the hips.
fn flirt(p: &mut Pose, rig: &Rig, anim: &Anim, frame: &AnticFrame) {
    let time = frame.time;
    let t = frame.progress;
    let k = frame.weight();
    let pose = envelope(t, 0.0, 0.08, 0.92, 1.0) * k;
    let twirl = envelope(t, 0.02, 0.1, 0.34, 0.42) * k;
    let kiss = envelope(t, 0.38, 0.46, 0.56, 0.6) * k;
    let blow = envelope(t, 0.54, 0.6, 0.66, 0.74) * k;
    let shimmy = envelope(t, 0.7, 0.76, 0.92, 0.98) * k;
    // The hip popped out over her right leg, her right fist resting on it,
    // her head tilted and turned toward the watcher. Her open left hand
    // does the flirting.
    p.r(J::Hips, Quat::from_rotation_z(-0.12 * pose));
    p.r(J::Torso, Quat::from_rotation_z(0.1 * pose));
    p.r(
        J::Head,
        Quat::from_rotation_z(-0.14 * pose) * Quat::from_rotation_y(0.18 * pose),
    );
    p.r(J::LegL, fwd(0.12 * pose));
    p.r(J::ShinL, fwd(-0.2 * pose));
    // Her arms are posed outright for each beat, over whatever her idle
    // or her kind's fidget was doing with them.
    let reach = |p: &mut Pose, j: J, target: Quat, w: f32| {
        p.rot[j as usize] = p.rot[j as usize].slerp(target, w.clamp(0.0, 1.0));
    };
    // Each hand owns only its part of the gesture. An occupied socket
    // keeps the incoming equipment pose rather than bringing a prop to
    // the belt, hair or lips.
    if anim.free_grip(rig, GripSide::Right) {
        reach(
            p,
            J::ArmR,
            Quat::from_rotation_z(-0.52) * fwd(-0.32) * Quat::from_rotation_y(1.25),
            pose,
        );
        reach(p, J::ForeR, fwd(1.75), pose);
    }
    if anim.free_palm(rig, GripSide::Left) {
        // Her left hand up at the side of her head, winding a lock of hair.
        let wind = (time * 7.0).sin();
        // Raised forward first, then out to her side, so it rises beside
        // her head rather than across her face.
        reach(p, J::ArmL, fwd(2.1) * Quat::from_rotation_z(0.65), twirl);
        reach(p, J::ForeL, fwd(2.0), twirl);
        reach(p, J::HandL, Quat::from_rotation_x(0.45 * wind), twirl);
        // The kiss: fingers to her lips, then swept out toward the watcher.
        reach(p, J::ArmL, fwd(1.05) * Quat::from_rotation_z(-0.5), kiss);
        reach(p, J::ForeL, fwd(2.2), kiss);
        reach(p, J::ArmL, fwd(1.5) * Quat::from_rotation_z(0.4), blow);
        reach(p, J::ForeL, fwd(0.25), blow);
        p.r(J::Head, bow(0.08 * kiss - 0.06 * blow));
    }
    // A shimmy of the shoulders over a swish of the hips.
    p.r(
        J::Torso,
        Quat::from_rotation_y((time * 15.0).sin() * 0.12 * shimmy),
    );
    p.r(
        J::Hips,
        Quat::from_rotation_z((time * 5.0).sin() * 0.1 * shimmy),
    );
}

/// A whole number of turns over a gag's progress, so spins start and end square.
fn spins(progress: f32, turns: f32) -> f32 {
    ease(progress) * TAU * turns
}

/// Little bits of fun while the player is away. `k` fades the gag in and
/// out; `progress` runs 0 to 1 over it, for spins and laps that must close.
fn antics(p: &mut Pose, rig: &Rig, frame: &mut AnticFrame) {
    let AnticFrame {
        time,
        gag,
        progress,
        ..
    } = *frame;
    let k = frame.weight();
    let beat = time * TAU * 1.6;
    match rig.plan {
        Plan::Biped => match (rig.style, gag % 2) {
            (Style::Caster, 0) => {
                // Twirls the staff like a baton.
                p.r(J::ArmR, fwd(0.9 * k) * Quat::from_rotation_z(-0.3 * k));
                p.r(J::ForeR, fwd(0.8 * k));
                p.r(J::HandR, Quat::from_rotation_z(frame.spin(6.0)));
                p.r(J::Head, Quat::from_rotation_y(-0.3 * k) * bow(0.2 * k));
            }
            (Style::Caster, _) => {
                // Floats cross-legged in meditation.
                p.o(J::Lift, Vec3::Y * (0.28 + (time * 1.7).sin() * 0.04) * k);
                for (leg, shin, side) in [(J::LegL, J::ShinL, 1.0f32), (J::LegR, J::ShinR, -1.0)] {
                    p.r(leg, Quat::from_rotation_y(side * 0.7 * k) * fwd(1.5 * k));
                    p.r(shin, fwd(-2.3 * k));
                }
                for (arm, fore, side) in [(J::ArmL, J::ForeL, 1.0f32), (J::ArmR, J::ForeR, -1.0)] {
                    p.r(arm, Quat::from_rotation_z(side * 0.35 * k) * fwd(0.4 * k));
                    p.r(fore, fwd(1.0 * k));
                }
                p.r(J::Head, bow(0.15 * k));
            }
            (Style::Sentinel, 0) => {
                // Marches on the spot and salutes.
                let step = beat.sin();
                p.r(J::LegL, fwd(1.1 * step.max(0.0) * k));
                p.r(J::ShinL, fwd(-1.3 * step.max(0.0) * k));
                p.r(J::LegR, fwd(1.1 * (-step).max(0.0) * k));
                p.r(J::ShinR, fwd(-1.3 * (-step).max(0.0) * k));
                p.o(J::Lift, Vec3::Y * 0.03 * step.abs() * k);
                p.r(J::ArmR, Quat::from_rotation_z(-1.3 * k) * fwd(0.5 * k));
                p.r(J::ForeR, fwd(2.0 * k));
                p.r(J::Head, bow(-0.1 * k));
            }
            (Style::Sentinel, _) => {
                // Polishes the shield with a gauntlet.
                p.r(J::ArmL, fwd(0.9 * k) * Quat::from_rotation_z(-0.3 * k));
                p.r(J::ForeL, fwd(0.9 * k));
                let rub = time * 9.0;
                p.r(
                    J::ArmR,
                    fwd((0.9 + 0.2 * rub.cos()) * k)
                        * Quat::from_rotation_z((0.25 + 0.25 * rub.sin()) * k),
                );
                p.r(J::ForeR, fwd(1.1 * k));
                p.r(J::Head, bow(0.35 * k) * Quat::from_rotation_y(0.3 * k));
            }
            (Style::Scout, 0) => {
                // Juggles the dagger.
                let toss = (time * 9.0).sin();
                p.r(J::ArmR, fwd(0.7 * k));
                p.r(J::ForeR, fwd((1.0 + 0.6 * toss) * k));
                p.r(J::HandR, Quat::from_rotation_x(frame.spin(9.0)));
                p.r(J::ArmL, fwd(0.6 * k));
                p.r(J::ForeL, fwd((1.0 - 0.6 * toss) * k));
                p.r(J::Head, bow(-0.35 * k + 0.15 * toss * k));
            }
            (Style::Scout, _) => {
                // Tiptoes in place, looking about with exaggerated stealth.
                let step = (time * 2.6).sin();
                p.o(J::Lift, Vec3::Y * -0.08 * k);
                p.r(J::LegL, fwd(0.9 * step.max(0.0) * k));
                p.r(J::ShinL, fwd(-1.4 * step.max(0.0) * k));
                p.r(J::LegR, fwd(0.9 * (-step).max(0.0) * k));
                p.r(J::ShinR, fwd(-1.4 * (-step).max(0.0) * k));
                p.r(J::Torso, bow(0.35 * k));
                for (arm, fore) in [(J::ArmL, J::ForeL), (J::ArmR, J::ForeR)] {
                    p.r(arm, fwd(0.7 * k));
                    p.r(fore, fwd(1.3 * k));
                }
                p.r(J::Head, Quat::from_rotation_y((time * 1.3).sin() * 0.8 * k));
            }
            (Style::Guardian, _) => {
                // The robot locks each joint in turn. Swivel above the
                // hips so the stone feet keep their grip on the floor.
                let lock = |phase: f32| stepped(phase.sin(), 0.22);
                let shoulder = lock(time * 2.0);
                let elbow = lock(time * 2.0 + 1.0);
                for (arm, fore, side) in [(J::ArmL, J::ForeL, 1.0), (J::ArmR, J::ForeR, -1.0)] {
                    p.r(arm, fwd((0.8 + side * 0.7 * shoulder) * k));
                    p.r(fore, fwd(PI * 0.25 * (1.0 + side * elbow) * k));
                }
                p.r(J::Head, Quat::from_rotation_y(0.8 * lock(time * 1.5) * k));
                p.r(J::Torso, Quat::from_rotation_y(0.35 * lock(time) * k));
            }
            (Style::Hobgoblin, 1) => {
                // A suspicious lookout: lean in, check one side, then the other.
                // Keep the hands down; either may be empty or carrying gear.
                let left = envelope(progress, 0.08, 0.23, 0.36, 0.50);
                let right = envelope(progress, 0.39, 0.56, 0.71, 0.89);
                let scan = left - right;
                p.r(
                    J::Neck,
                    bow(0.13 * k) * Quat::from_rotation_y(0.16 * scan * k),
                );
                p.r(
                    J::Head,
                    Quat::from_rotation_y(0.68 * scan * k)
                        * Quat::from_rotation_z(-0.20 * scan * k)
                        * bow(-0.23 * k),
                );
            }
            (Style::Zombie, 0) => {
                // Its head drops off; it catches it and puts it back.
                let drop = ease(progress * 3.0) * ease((1.0 - progress) * 3.0) * k;
                p.o(J::Head, Vec3::new(0.0, -0.62, 0.36) * drop);
                p.r(
                    J::Head,
                    Quat::from_rotation_x(1.2 * drop) * Quat::from_rotation_z(0.6 * drop),
                );
                for arm in [J::ArmL, J::ArmR] {
                    p.r(arm, fwd(1.0 * k));
                }
                p.r(J::ForeL, fwd(0.5 * k));
                p.r(J::ForeR, fwd(0.5 * k));
            }
            (Style::Zombie, _) => {
                // A shuffling graveyard dance, claws up.
                let side = (time * 2.2).sin();
                p.o(J::Lift, Vec3::X * 0.12 * side * k);
                p.r(J::Lift, Quat::from_rotation_z(-0.12 * side * k));
                p.r(J::ArmL, Quat::from_rotation_z(1.0 * k) * fwd(0.6 * k));
                p.r(J::ArmR, Quat::from_rotation_z(-0.4 * k) * fwd(1.2 * k));
                p.r(J::ForeL, fwd(1.2 * k));
                p.r(J::ForeR, fwd(0.9 * k));
                p.r(J::Head, Quat::from_rotation_z(0.35 * side * k));
            }
            (Style::Vampire, 0) => {
                // A swirling pirouette, cloak flared.
                p.r(J::Lift, Quat::from_rotation_y(frame.spin(3.0)));
                p.o(J::Lift, Vec3::Y * 0.06 * k);
                p.r(J::ArmL, Quat::from_rotation_z(1.3 * k));
                p.r(J::ArmR, Quat::from_rotation_z(-1.3 * k));
            }
            (Style::Vampire, _) => {
                // Hides behind the cloak and rises, very dramatically.
                p.o(J::Lift, Vec3::Y * 0.18 * k);
                p.r(J::ArmL, fwd(1.4 * k) * Quat::from_rotation_z(-0.7 * k));
                p.r(J::ForeL, fwd(1.5 * k));
                p.r(J::Head, bow(0.25 * k) * Quat::from_rotation_y(-0.3 * k));
            }
            (_, 0) => jig(p, time, k),
            _ => stretch(p, time, k),
        },
        Plan::Bird => match gag {
            0 => zoomies(p, frame, 0.55, 2.0),
            _ => {
                // Head-bob dance with side steps.
                let b = beat.sin();
                p.r(J::Neck, bow((0.5 + 0.5 * b) * k));
                p.o(
                    J::Lift,
                    Vec3::new(0.08 * (beat * 0.5).sin(), 0.04 * b.abs(), 0.0) * k,
                );
                p.r(J::LegL, fwd(0.4 * b.max(0.0) * k));
                p.r(J::LegR, fwd(0.4 * (-b).max(0.0) * k));
            }
        },
        Plan::Quadruped => match (rig.style, gag) {
            (_, 1) => {
                // Bucks, kicking out behind.
                let kick = (time * 5.0).sin().max(0.0) * k;
                p.r(J::Lift, Quat::from_rotation_x(0.3 * kick));
                p.o(J::Lift, Vec3::Y * 0.05 * kick);
                p.r(J::BL, fwd(-kick));
                p.r(J::BR, fwd(-1.1 * kick));
                p.r(J::Neck, bow(0.6 * kick));
            }
            (Style::Unicorn, _) | (_, 0) => {
                // Rears up, pawing the air.
                p.r(J::Lift, Quat::from_rotation_x(-0.65 * k));
                p.o(J::Lift, Vec3::new(0.0, 0.18, -0.3) * k);
                let paw = (time * 8.0).sin();
                p.r(J::FL, fwd((1.1 + 0.4 * paw) * k));
                p.r(J::FLs, fwd(-1.5 * k));
                p.r(J::FR, fwd((1.1 - 0.4 * paw) * k));
                p.r(J::FRs, fwd(-1.5 * k));
                p.r(J::Neck, bow(-0.4 * k));
            }
            _ => zoomies(p, frame, 0.7, 2.0),
        },
        Plan::Centaur => {
            // A hoof-stamping dance, arms high.
            let b = beat.sin();
            p.r(J::FL, fwd(0.8 * b.max(0.0) * k));
            p.r(J::FR, fwd(0.8 * (-b).max(0.0) * k));
            p.r(J::Torso, Quat::from_rotation_y(0.4 * b * k));
            p.r(J::ArmL, Quat::from_rotation_z(2.4 * k));
            p.r(J::ArmR, Quat::from_rotation_z(-2.4 * k));
            p.r(J::Head, Quat::from_rotation_z(0.2 * b * k));
        }
        Plan::Serpent => {
            if gag != 0 {
                // Chases its own tail.
                p.r(J::Lift, Quat::from_rotation_y(frame.spin(3.0)));
            }
        }
        Plan::Arthropod | Plan::Marker | Plan::Rooted => {}
        Plan::Floater => match gag {
            0 => {
                // Loop the loop.
                let a = spins(progress, 2.0);
                p.o(
                    J::Lift,
                    Vec3::new(0.0, (1.0 - a.cos()) * 0.45, a.sin() * 0.45) * k,
                );
            }
            _ => {
                p.r(J::Lift, Quat::from_rotation_y(frame.spin(5.0)));
                p.o(J::Lift, Vec3::Y * 0.4 * k);
            }
        },
    }
}

/// A jig: hops, kicks and waving arms.
fn jig(p: &mut Pose, time: f32, k: f32) {
    let b = (time * TAU * 1.6).sin();
    p.o(J::Lift, Vec3::Y * 0.07 * b.abs() * k);
    p.r(J::LegL, fwd(0.7 * b.max(0.0) * k));
    p.r(J::ShinL, fwd(-0.9 * b.max(0.0) * k));
    p.r(J::LegR, fwd(0.7 * (-b).max(0.0) * k));
    p.r(J::ShinR, fwd(-0.9 * (-b).max(0.0) * k));
    p.r(J::ArmL, Quat::from_rotation_z((1.6 + 0.5 * b) * k));
    p.r(J::ArmR, Quat::from_rotation_z(-(1.6 - 0.5 * b) * k));
    p.r(J::ForeL, fwd(0.6 * k));
    p.r(J::ForeR, fwd(0.6 * k));
    p.r(J::Torso, Quat::from_rotation_z(0.12 * b * k));
    p.r(J::Head, Quat::from_rotation_z(-0.2 * b * k));
}

/// A long yawn and a stretch, arms over the head.
fn stretch(p: &mut Pose, time: f32, k: f32) {
    let wave = (time * 1.5).sin() * 0.1;
    p.r(J::ArmL, Quat::from_rotation_z((2.7 + wave) * k));
    p.r(J::ArmR, Quat::from_rotation_z(-(2.7 - wave) * k));
    p.r(J::ForeL, Quat::from_rotation_z(0.3 * k));
    p.r(J::ForeR, Quat::from_rotation_z(-0.3 * k));
    p.r(J::Torso, bow(-0.25 * k) * Quat::from_rotation_z(wave * k));
    p.r(J::Head, bow(-0.45 * k));
    p.o(J::Lift, Vec3::Y * 0.03 * k);
}

/// Racing round in a little circle, legs a blur.
fn zoomies(p: &mut Pose, frame: &mut AnticFrame, radius: f32, turns: f32) {
    let progress = frame.progress;
    let k = frame.weight();
    let r = radius * k;
    let a = spins(progress, 2.0);
    p.o(J::Lift, Vec3::new((1.0 - a.cos()) * r, 0.0, a.sin() * r));
    p.r(J::Lift, Quat::from_rotation_y(frame.spin(turns)));
    let run = progress * 120.0;
    for (j, phase) in [
        (J::LegL, 0.0),
        (J::LegR, PI),
        (J::FL, 0.0),
        (J::FR, PI),
        (J::BL, PI),
        (J::BR, 0.0),
    ] {
        p.r(j, fwd((run + phase).sin() * 0.8 * k));
    }
    p.r(J::Neck, bow(0.4 * k));
}

/// A bell over part of a repeating cycle: 0 outside [start, end] of each
/// `period` seconds, rising smoothly to 1 in the middle.
fn every(time: f32, period: f32, start: f32, end: f32) -> f32 {
    let t = time.rem_euclid(period);
    if t < start || t > end {
        0.0
    } else {
        ((t - start) / (end - start) * PI).sin().powi(2)
    }
}

/// Idle behaviour: breathing, weight shifts and looking about, with a
/// signature fidget every few seconds that fits the creature.
fn idle(p: &mut Pose, rig: &Rig, time: f32, seed: f32, k: f32, anim: &Anim) {
    let free_left_palm = anim.free_palm(rig, GripSide::Left);
    let look = (time * 0.37).sin() * 0.3 + (time * 0.13).sin() * 0.2;
    let sway = (time * 0.6).sin();
    match rig.plan {
        Plan::Biped => {
            if !stance::relaxed(rig.style) {
                p.r(J::Lift, Quat::from_rotation_z(sway * 0.025 * k));
            }
            p.r(J::Hips, Quat::from_rotation_z(-sway * 0.04 * k));
            if rig.humanoid.is_some_and(|body| body.woman)
                && !matches!(rig.style, Style::Zombie | Style::Guardian)
            {
                // She rests her weight on one leg, as the women stand on the
                // concept sheets: the hip rises over it, the shoulders and
                // head counter it, and the free knee softens. The side
                // changes now and then, easing across.
                let side = (time * 0.07 + seed).sin();
                let side = 2. * ease((side + 0.4) / 0.8) - 1.;
                p.r(J::Hips, Quat::from_rotation_z(0.07 * side * k));
                p.r(J::Torso, Quat::from_rotation_z(-0.08 * side * k));
                p.r(J::Head, Quat::from_rotation_z(0.05 * side * k));
                let (free, shin) = if side > 0.0 {
                    (J::LegR, J::ShinR)
                } else {
                    (J::LegL, J::ShinL)
                };
                p.r(free, fwd(0.1 * side.abs() * k));
                p.r(shin, fwd(-0.16 * side.abs() * k));
                // Now and then, with her weight on her left leg, her free
                // left hand comes to rest on that hip.
                let mood = ease(((time * 0.045 + seed * 1.7).sin() - 0.1) / 0.4);
                let hand = if free_left_palm {
                    side.max(0.0) * mood * k
                } else {
                    0.0
                };
                p.claim_idle_hand(GripSide::Left, hand);
                // Let the elbow travel outward. The forearm already has a
                // resting bend from biped_pose, so leave room for the hand
                // to wrap forward over the belt instead of through the ribs.
                p.r(
                    J::ArmL,
                    Quat::from_rotation_z(0.59 * hand)
                        * fwd(-0.13 * hand)
                        * Quat::from_rotation_y(-1.19 * hand),
                );
                p.r(J::ForeL, fwd(1.35 * hand));
                // Every so often she tosses her head back and aside; long
                // hair, hung as its own drape, swings with it.
                let beat = (time / 11.0 + seed * 0.37).fract();
                let toss = if beat < 0.07 {
                    (PI * beat / 0.07).sin().powi(2) * k
                } else {
                    0.0
                };
                let aside = if seed.fract() < 0.5 { 1.0 } else { -1.0 };
                p.r(
                    J::Head,
                    Quat::from_rotation_y(0.4 * aside * toss) * bow(-0.22 * toss),
                );
                p.r(J::Torso, Quat::from_rotation_y(-0.08 * aside * toss));
                p.r(J::HandL, Quat::from_rotation_z(0.55 * hand));
            }
            p.r(J::LegL, Quat::from_rotation_z(sway * 0.03 * k));
            p.r(J::LegR, Quat::from_rotation_z(sway * 0.03 * k));
            p.r(J::Head, Quat::from_rotation_y(look * k));
            match rig.style {
                Style::Hero => {
                    // Lifts the blade to look along its edge.
                    let f = every(time, 8.0, 4.5, 7.0) * k;
                    p.r(J::ArmR, fwd(0.9 * f) * Quat::from_rotation_z(0.25 * f));
                    p.r(J::ForeR, fwd(0.9 * f));
                    p.r(J::HandR, fwd(0.9 * f) * Quat::from_rotation_z(0.6 * f));
                    p.r(J::Head, Quat::from_rotation_y(-0.35 * f) * bow(0.15 * f));
                }
                Style::Caster if free_left_palm => {
                    // Raises a palm to the orb, which it studies.
                    let f = every(time, 7.0, 3.5, 6.3) * k;
                    p.r(J::ArmL, fwd(1.1 * f) * Quat::from_rotation_z(0.2 * f));
                    p.r(J::ForeL, fwd(0.8 * f + (time * 5.0).sin() * 0.08 * f));
                    p.r(J::ArmR, fwd(0.25 * f));
                    p.r(J::Head, Quat::from_rotation_y(0.25 * f) * bow(-0.1 * f));
                }
                Style::Sentinel => {
                    // Settles the shield and rolls a shoulder.
                    let f = every(time, 6.5, 3.8, 5.8) * k;
                    p.r(J::ArmL, fwd(0.55 * f));
                    p.r(J::ForeL, fwd(0.7 * f));
                    p.r(J::Torso, Quat::from_rotation_z(0.06 * f));
                }
                Style::Scout => {
                    // Quick glances and a compact grip check. Bring up the arm
                    // and turn the forearm with the hand, rather than spinning
                    // the hand on its cuff while keeping the elbow straight.
                    let dart = (ease(0.5 + 1.5 * (time * 0.9).sin()) - 0.5) * 0.9;
                    p.r(J::Head, Quat::from_rotation_y(dart * k));
                    p.o(J::Lift, Vec3::Y * -0.03 * k);
                    let lift = every(time, 5.5, 3.0, 4.2) * k;
                    // A start time in seconds within the 5.5 s cycle, not π.
                    #[allow(clippy::approx_constant)]
                    let turn = every(time, 5.5, 3.14, 4.06) * k;
                    p.r(
                        J::ArmR,
                        fwd(0.36 * lift) * Quat::from_rotation_z(-0.1 * lift),
                    );
                    p.r(
                        J::ForeR,
                        fwd(0.66 * lift) * Quat::from_rotation_y(0.28 * turn),
                    );
                    p.r(
                        J::HandR,
                        Quat::from_rotation_y(0.56 * turn) * fwd(0.14 * turn),
                    );
                }
                Style::Guardian => {
                    // A slow, grinding scan of the room.
                    p.r(
                        J::Head,
                        Quat::from_rotation_y((time * 0.22).sin() * 0.6 * k),
                    );
                    p.r(
                        J::Torso,
                        Quat::from_rotation_y((time * 0.22).sin() * 0.12 * k),
                    );
                }
                Style::Hobgoblin => {
                    // The head twitches, then cocks as if catching a sound.
                    let twitch = ((time * 4.3).sin() * (time * 1.7).sin()).max(0.0) * 0.25;
                    let listen = every(time, 6.0, 2.5, 5.0) * k;
                    p.r(J::Neck, bow(-0.08 * listen));
                    p.r(
                        J::Head,
                        Quat::from_rotation_y(-0.32 * listen)
                            * Quat::from_rotation_z(twitch * k + 0.18 * listen)
                            * bow(0.10 * listen),
                    );
                }
                Style::Zombie => {
                    // Sways and lolls.
                    p.r(
                        J::Lift,
                        Quat::from_rotation_z((time * 0.8).sin() * 0.08 * k),
                    );
                    p.r(
                        J::Head,
                        Quat::from_rotation_z((time * 0.55).sin() * 0.35 * k) * bow(0.15 * k),
                    );
                    p.r(J::ArmL, fwd((time * 0.7).sin() * 0.15 * k));
                    p.r(J::ArmR, fwd((time * 0.7 + 1.5).sin() * 0.15 * k));
                }
                Style::Vampire => {
                    // Still and watchful, with a slow tilt of the head.
                    p.r(
                        J::Head,
                        Quat::from_rotation_z((time * 0.3).sin() * 0.12 * k),
                    );
                    p.o(J::Lift, Vec3::Y * ((time * 0.9).sin() * 0.012 * k));
                    if free_left_palm {
                        let f = every(time, 9.0, 5.0, 8.0) * k;
                        p.r(J::ArmL, fwd(0.9 * f) * Quat::from_rotation_z(-0.5 * f));
                        p.r(J::ForeL, fwd(1.3 * f));
                    }
                }
                Style::Yeti => {
                    // Heavy breaths, and now and then beats its chest.
                    p.r(J::Torso, bow((time * 1.2).sin() * 0.05 * k));
                    let f = if anim.both_grips_free(rig) {
                        every(time, 9.0, 5.5, 7.5) * k
                    } else {
                        0.0
                    };
                    let beat = (time * 12.0).sin();
                    for (side, arm, fore, hand) in [
                        (1.0, J::ArmL, J::ForeL, J::HandL),
                        (-1.0, J::ArmR, J::ForeR, J::HandR),
                    ] {
                        // Keep the elbow out and fold the forearm across
                        // the chest. Each fist comes back as the other winds
                        // up, instead of both fists pushing into empty air.
                        let tap = (1.0 + side * beat) * 0.5;
                        p.r(
                            arm,
                            Quat::from_rotation_y(-side * (0.24 + 0.51 * tap) * f)
                                * fwd((0.13 + 0.52 * (1.0 - tap)) * f),
                        );
                        p.r(fore, fwd((1.05 + 1.23 * tap) * f));
                        p.r(hand, fwd(0.50 * tap * f));
                    }
                    p.r(J::Head, bow(-0.3 * f));
                }
                _ => {}
            }
        }
        Plan::Quadruped | Plan::Centaur => {
            p.r(
                J::Tail,
                Quat::from_rotation_y((time * 2.1).sin() * 0.35 * k),
            );
            p.r(J::Body, Quat::from_rotation_z(sway * 0.02 * k));
            if rig.plan == Plan::Centaur {
                p.r(J::Head, Quat::from_rotation_y(look * k));
                return;
            }
            // Grazes, then lifts its head; stamps a forefoot now and then.
            let graze = every(time, 10.0, 4.0, 8.5) * k;
            let chew = (time * 6.0).sin() * 0.05 * graze;
            p.r(
                J::Neck,
                bow((1.15 + chew) * graze) * Quat::from_rotation_y(look * 0.4 * (k - graze)),
            );
            p.r(J::Snout, bow(0.35 * graze));
            let stamp = every(time + seed, 7.0, 1.0, 1.6) * k;
            p.r(J::FL, fwd(0.5 * stamp));
            p.r(J::FLs, fwd(-0.9 * stamp));
        }
        Plan::Arthropod
        | Plan::Bird
        | Plan::Serpent
        | Plan::Floater
        | Plan::Rooted
        | Plan::Marker => {}
    }
}

/// Peck with the existing neck reach, but plant the toes before pitching the
/// breast. Ease the support in and out while the load is still small.
fn idle_ground_bird(p: &mut Pose, time: f32, weight: f32) -> f32 {
    let scan = stepped((time * 1.3).sin() * 4.0, 0.52) * 0.08;
    p.r(J::Neck, Quat::from_rotation_y(scan * weight));
    let f = every(time, 5.0, 2.8, 3.8) * weight;
    let peck = (time * 14.0).sin().max(0.0);
    p.r(J::Neck, bow((1.6 + 0.2 * peck) * f));
    p.r(J::Head, bow(0.4 * f));
    p.r(J::Body, bow(0.25 * f));
    envelope(time.rem_euclid(5.0), 2.65, 2.8, 3.8, 3.95) * weight
}

/// A shared visual beat for the reaching arm and the linen that trails it.
pub(super) fn spectral_reach(phase: f32) -> f32 {
    envelope(phase, 0.18, Move::Strike.impact(), 0.55, 1.0)
}

fn ghost_arms_free(motion: Option<Move>) -> bool {
    matches!(motion, None | Some(Move::SpectralTouch))
}

/// The legless body hovers and carries its arms forward instead of walking.
fn ghost_hover(p: &mut Pose, time: f32, seed: f32, speed: f32, bank: f32, free_arms: bool) {
    // At rest the whole figure drifts, with the chest following and the
    // head counterturning slightly. There is no grounded hip or knee shift.
    let idle = 1.0 - ease(speed * 4.0);
    let (float, lead) = (time * 1.75 + seed).sin_cos();
    p.o(
        J::Lift,
        Vec3::new(
            0.026 * lead * idle,
            0.10 + 0.038 * (time * 2.05 + seed).sin(),
            0.013 * float * idle,
        ),
    );
    p.r(
        J::Torso,
        bow(0.13 * ease(speed * 3.0)) * Quat::from_rotation_z(-0.055 * lead * idle - 0.24 * bank),
    );
    p.r(
        J::Head,
        Quat::from_rotation_y(0.16 * float * idle)
            * Quat::from_rotation_z(0.037 * lead * idle + 0.13 * bank),
    );
    if free_arms {
        let drift = (time * 1.4 + seed).sin();
        for (arm, fore, reach, spread, bend) in [
            (
                J::ArmL,
                J::ForeL,
                0.60 - idle * (0.20 + 0.075 * float),
                0.32 + 0.09 * drift,
                0.48 - idle * (0.09 + 0.10 * lead),
            ),
            (
                J::ArmR,
                J::ForeR,
                0.34 + idle * (0.04 + 0.08 * lead),
                -0.34 + 0.07 * drift,
                0.27 + 0.07 * idle * float,
            ),
        ] {
            p.r(arm, fwd(reach) * Quat::from_rotation_z(spread));
            p.r(fore, fwd(bend));
        }
    }
}

/// Blend directly from anticipation to contact. Independent ramps can
/// briefly return a limb to rest in the middle of the swing.
fn attack_phases(m: Move, t: f32, ready: f32, hold: f32) -> (f32, f32) {
    let drive = ease((t - ready) / (m.impact() - ready));
    let windup = ease(t / ready) * (1.0 - drive);
    (windup, drive * (1.0 - ease((t - hold) / (1.0 - hold))))
}

/// A hand gesture may use only a free grip. The right-hand carry normally
/// fades during an action; restore its weight when that grip is not acting.
fn free_gesture_chain(
    p: &mut Pose,
    hands: HandAvailability,
    side: GripSide,
    carry_blend: f32,
) -> Option<[J; 3]> {
    if hands.free_grip(side) {
        Some(side.arm_chain())
    } else {
        if side == GripSide::Right {
            p.r(side.joint(), fwd(-0.8 * carry_blend));
        }
        None
    }
}

/// A spell keeps occupied hands in their carry whenever possible. A caster
/// with both grips occupied braces the props low and summons between them,
/// rather than waving a blade or staff as though it were an open palm.
fn invocation_pose(
    p: &mut Pose,
    rig: &Rig,
    kind: InvocationKind,
    hands: HandAvailability,
    gather: f32,
    release: f32,
    busy: f32,
) -> InvocationHands {
    let gesture = kind.hands(hands);
    for side in GripSide::ALL {
        let sign = if side == GripSide::Left { 1.0 } else { -1.0 };
        let chain = free_gesture_chain(p, hands, side, busy);
        if gesture == InvocationHands::Braced {
            // A modeled pole already has an authored carry direction. Keep
            // both props there, even when a disclosed item replaces the
            // cosmetic, rather than rotating a shaft across the platform.
            if !rig.authored_grips.contains(&true) {
                let [arm, fore, _] = side.arm_chain();
                let weight = gather + release;
                p.r(
                    arm,
                    fwd(0.18 * gather + 0.40 * release)
                        * Quat::from_rotation_z(sign * 0.23 * weight),
                );
                p.r(fore, fwd(0.30 * gather + 0.15 * release));
            }
        } else if let Some([arm, fore, _]) = chain {
            if kind == InvocationKind::Hex {
                // Shape the gathering and release in front of the chest,
                // not along the shoulder line of a T-pose.
                p.r(
                    arm,
                    fwd(0.64 * gather + 1.32 * release)
                        * Quat::from_rotation_z(sign * (0.28 * gather + 0.25 * release)),
                );
                p.r(fore, fwd(1.12 * gather + 0.12 * release));
            } else if gesture == InvocationHands::Lead(side) {
                p.r(
                    arm,
                    fwd(0.9 * gather + 1.5 * release) * Quat::from_rotation_z(sign * 0.2 * gather),
                );
            } else {
                p.r(
                    arm,
                    fwd(1.1 * gather + 0.5 * release) * Quat::from_rotation_z(sign * 0.4 * gather),
                );
                p.r(fore, fwd(1.0 * gather));
            }
        }
    }
    gesture
}

/// Readable upper-body release cue for the game's physical missiles. The
/// launch frame is shared with the disclosed flight; neither a new projectile
/// nor an undisclosed prop is created by the pose.
fn projectile_pose(
    p: &mut Pose,
    rig: &Rig,
    motion: ProjectileMotion,
    t: f32,
    hands: HandAvailability,
    busy: f32,
) {
    let (gather, release) = attack_phases(Move::Projectile(motion), t, 0.28, 0.67);
    let weight = gather + release;
    let lead = match motion {
        ProjectileMotion::Launch(side, _) => Some(side),
        ProjectileMotion::Toss => hands.lead_grip(),
        ProjectileMotion::Brace => None,
    };
    for side in GripSide::ALL {
        if Some(side) != lead {
            free_gesture_chain(p, hands, side, busy);
        }
    }
    match motion {
        ProjectileMotion::Launch(side, item) => {
            // Keep the attached prop in the forward part of the silhouette.
            // The actual arm lengths, not the model's nominal size, set reach.
            let [arm, fore, hand] = side.arm_chain();
            let shoulder = rig.rest[arm as usize];
            let length = rig.rest[fore as usize].length() + rig.rest[hand as usize].length();
            let sign = shoulder.x.signum();
            let toward = if item == tor_client_3d_model::ItemModel::Crossbow {
                0.60
            } else {
                0.80
            };
            let reach = length * (toward - 0.08 * gather);
            let wrist = shoulder + Vec3::new(-sign * 0.16 * length, -0.16 * length, reach);
            reach_hand(
                p,
                rig,
                side,
                wrist,
                Vec3::new(sign, -0.6, 0.0),
                Quat::IDENTITY,
                weight,
            );
            // A second gesture is authorized only by a free physical grip.
            let support = GripSide::ALL.into_iter().find(|s| *s != side);
            if let Some(support) = support.filter(|s| hands.free_grip(*s)) {
                let [arm, fore, hand] = support.arm_chain();
                let shoulder = rig.rest[arm as usize];
                let length = rig.rest[fore as usize].length() + rig.rest[hand as usize].length();
                let sign = shoulder.x.signum();
                let wrist = shoulder
                    + Vec3::new(
                        -sign * length * 0.38,
                        -0.25 * length,
                        length * (0.48 - 0.14 * release),
                    );
                reach_hand(
                    p,
                    rig,
                    support,
                    wrist,
                    Vec3::new(sign, -0.5, 0.0),
                    Quat::IDENTITY,
                    weight,
                );
            }
            p.r(J::Torso, bow(0.03 * gather - 0.06 * release));
        }
        ProjectileMotion::Toss => {
            if let Some(side) = lead {
                let [arm, fore, hand] = side.arm_chain();
                let sign = rig.rest[arm as usize].x.signum();
                for (joint, rotation) in [
                    (
                        arm,
                        fwd(-0.6 * gather + 1.35 * release) * Quat::from_rotation_z(-0.25 * sign),
                    ),
                    (fore, fwd(1.0 * gather + 0.16 * release)),
                    (hand, fwd(-0.18 * gather + 0.20 * release)),
                ] {
                    let target = &mut p.rot[joint as usize];
                    *target = target.slerp(rotation, weight);
                }
                p.r(
                    J::Torso,
                    Quat::from_rotation_y(sign * (0.18 * gather - 0.10 * release)),
                );
            } else {
                p.r(J::Torso, bow(0.10 * release));
            }
        }
        ProjectileMotion::Brace => p.r(J::Torso, bow(-0.06 * gather + 0.09 * release)),
    }
    p.r(J::Head, bow(-0.04 * gather + 0.06 * release));
}

/// A shared upper-body cue can provide lower-body accents to a biped
/// without assuming that every pair of hands stands on two feet.
enum HandCueSupport {
    None,
    Lift(Vec3),
    Focus(f32),
}

impl HandCueSupport {
    fn apply_biped(self, p: &mut Pose, rig: &Rig) {
        match self {
            Self::None => {}
            Self::Lift(offset) => p.o(J::Lift, offset),
            Self::Focus(k) => {
                // A planted deep crouch puts both knees hard into a floor-length
                // robe. Keep a small weight shift when that garment is worn.
                let dip = if rig.robe.is_some() { 0.025 } else { 0.08 };
                p.o(J::Lift, Vec3::Y * (-dip * k));
                p.r(J::LegL, fwd(0.35 * k));
                p.r(J::LegR, fwd(-0.3 * k));
                p.r(J::ShinR, fwd(-0.3 * k));
            }
        }
    }
}

/// All models with the supported hand frame perform these nonweapon cues
/// using the same physical grip resolver. Each lower-body plan owns its feet.
fn hand_cue_pose(
    p: &mut Pose,
    rig: &Rig,
    m: Move,
    t: f32,
    hands: HandAvailability,
    carry_blend: f32,
) -> HandCueSupport {
    match m {
        Move::Cast(_) => {
            let (gather, release) = attack_phases(m, t, 0.29, 0.65);
            let gesture = invocation_pose(
                p,
                rig,
                InvocationKind::Cast,
                hands,
                gather,
                release,
                carry_blend,
            );
            let sign = match gesture {
                InvocationHands::Lead(GripSide::Right) => 1.0,
                InvocationHands::Lead(GripSide::Left) => -1.0,
                _ => 0.0,
            };
            p.r(
                J::Torso,
                Quat::from_rotation_y(sign * (0.25 * gather - 0.2 * release))
                    * bow(-0.12 * gather + 0.18 * release),
            );
            p.r(J::Head, bow(-0.15 * gather));
            HandCueSupport::Lift(Vec3::new(0.0, 0.04 * gather, 0.12 * release))
        }
        Move::Hex => {
            let (gather, release) = attack_phases(m, t, 0.27, 0.70);
            invocation_pose(
                p,
                rig,
                InvocationKind::Hex,
                hands,
                gather,
                release,
                carry_blend,
            );
            let k = gather + release;
            p.r(
                J::Head,
                bow(0.2 * k) * Quat::from_rotation_z((t * 18.0).sin() * 0.04 * k),
            );
            p.r(J::Torso, bow(-0.08 * gather + 0.11 * release));
            HandCueSupport::Lift(Vec3::Y * 0.06 * k)
        }
        Move::Filch => {
            rogue::filch(p, rig, hands, t, carry_blend);
            HandCueSupport::None
        }
        Move::Gesture | Move::Focus => {
            let focus = m == Move::Focus;
            let k = envelope(t, 0.0, 0.25, if focus { 0.8 } else { 0.7 }, 1.0);
            let lead = hands.lead_grip();
            // Use the actual available arm, not the prop in an occupied
            // socket. Ease toward a chest-height, outward assessment pose
            // so the observer's own hand never masks the opponent.
            for side in GripSide::ALL {
                let Some([arm, fore, hand]) = free_gesture_chain(p, hands, side, carry_blend)
                else {
                    continue;
                };
                let sign = if side == GripSide::Left { 1.0 } else { -1.0 };
                if Some(side) == lead {
                    let (upper, elbow, wrist, spread) = if focus {
                        (1.08, 0.64, -0.58, 0.28)
                    } else {
                        (0.60, 0.68, 0.0, 0.10)
                    };
                    for (joint, target) in [
                        (arm, fwd(upper) * Quat::from_rotation_z(sign * spread)),
                        (fore, fwd(elbow)),
                        (hand, fwd(wrist)),
                    ] {
                        let rot = &mut p.rot[joint as usize];
                        *rot = rot.slerp(target, k);
                    }
                } else if focus {
                    // Only a second free hand supplies the balancing gesture.
                    p.r(arm, fwd(0.5 * k) * Quat::from_rotation_z(sign * 0.3 * k));
                }
            }
            if focus {
                p.r(
                    J::Head,
                    Quat::from_rotation_z(0.18 * k * (t * 6.0).sin()) * bow(0.1 * k),
                );
                let sign = match lead {
                    Some(GripSide::Right) => 1.0,
                    Some(GripSide::Left) => -1.0,
                    None => 0.0,
                };
                p.r(J::Torso, Quat::from_rotation_y(sign * 0.25 * k));
                HandCueSupport::Focus(k)
            } else {
                // No pretend hand movement if both grips are occupied:
                // a head and chest acknowledgement still reads as a cue.
                p.r(
                    J::Head,
                    bow(if lead.is_some() { 0.1 * k } else { 0.18 * k }),
                );
                if lead.is_none() {
                    p.r(J::Torso, bow(0.06 * k));
                }
                HandCueSupport::None
            }
        }
        Move::Drain => {
            let reach = drain_reach(t);
            let draw = envelope(t, 0.4, 0.6, 0.85, 1.0);
            rogue::drain_action(p, hands, reach, draw, carry_blend);
            p.r(J::Torso, bow(0.25 * reach - 0.2 * draw));
            p.r(J::Head, bow(0.15 * reach - 0.45 * draw));
            let step = if rig.style == Style::Wraith {
                // The returning gesture must not rock the long shroud over
                // its already supported knees.
                Vec3::Z * (0.13 * reach)
            } else {
                Vec3::new(0.0, 0.05 * draw, 0.25 * reach - 0.1 * draw)
            };
            HandCueSupport::Lift(step)
        }
        Move::Projectile(motion) => {
            projectile_pose(p, rig, motion, t, hands, carry_blend);
            HandCueSupport::None
        }
        Move::Gaze => {
            let k = rogue::gaze_gesture(p, hands, t, carry_blend);
            if rig.style == Style::Medusa {
                HandCueSupport::None
            } else {
                HandCueSupport::Lift(Vec3::new(0.0, -0.03 * k, 0.06 * k))
            }
        }
        _ => unreachable!("only shared hand cues are dispatched here"),
    }
}

/// Keep bandaging separate from the props that occupy its hands. A kneeling
/// wearer holds those props low and outward, rather than pointing them down
/// into the floor or lifting them across the face.
fn mend_hands(p: &mut Pose, hands: HandAvailability, kneel: f32, wrap: f32) {
    let both_free = GripSide::ALL.into_iter().all(|side| hands.free_grip(side));
    for side in GripSide::ALL {
        let [arm, fore, hand] = side.arm_chain();
        let sign = if side == GripSide::Left { 1.0 } else { -1.0 };
        if !hands.free_grip(side) {
            p.r(
                arm,
                fwd(0.20 * kneel) * Quat::from_rotation_z(sign * 0.30 * kneel),
            );
            p.r(fore, fwd(0.50 * kneel));
            p.r(hand, Quat::from_rotation_y(sign * 0.48 * kneel));
        } else if both_free && side == GripSide::Left {
            // The exposed left forearm is the authored two-hand wrap target.
            p.r(arm, fwd(0.9 * kneel) * Quat::from_rotation_z(-0.35 * kneel));
            p.r(fore, fwd(1.1 * kneel));
        } else {
            // Either free hand can tend the wound on its own.
            p.r(
                arm,
                fwd((0.9 + 0.15 * wrap) * kneel)
                    * Quat::from_rotation_z(-sign * (0.5 + 0.2 * wrap) * kneel),
            );
            p.r(fore, fwd(1.3 * kneel));
        }
    }
}

/// Neutral authored carriage for a standing pair of arms. Gait, gestures
/// and the fall all refer to this same relaxed local frame.
#[derive(Clone, Copy)]
struct RelaxedBipedArm {
    splay: f32,
    bend: f32,
    wrist: f32,
}

impl RelaxedBipedArm {
    fn for_side(side: GripSide) -> Self {
        match side {
            GripSide::Left => Self {
                splay: 0.10,
                bend: 0.25,
                wrist: 0.0,
            },
            GripSide::Right => Self {
                splay: -0.10,
                bend: 0.30,
                wrist: -0.8,
            },
        }
    }

    fn rotations(self) -> [Quat; 3] {
        [
            Quat::from_rotation_z(self.splay),
            fwd(self.bend),
            fwd(self.wrist),
        ]
    }
}

/// Let the standing carriage yield to the shared terminal arm frame.
/// A large persistent reach (or a guarded wrist) must not be added again
/// to the fall's already authored loose-arm rotations.
fn release_biped_carriage(p: &mut Pose, rig: &Rig, fall: f32) {
    // The crawling body never uses standing-arm carriage in biped_pose.
    if fall <= 0.0 || !rig.has_hand_cues() || rig.model == CreatureModel::BileDemon {
        return;
    }
    for side in GripSide::ALL {
        let target = RelaxedBipedArm::for_side(side).rotations();
        for (joint, rotation) in side.arm_chain().into_iter().zip(target) {
            let current = &mut p.rot[joint as usize];
            if *current != rotation {
                *current = current.slerp(rotation, fall);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn biped_pose(
    p: &mut Pose,
    rig: &Rig,
    s: f32,
    w: f32,
    breath: f32,
    action: Option<(Move, f32)>,
    selection: WalkingCarriage,
    hands: HandAvailability,
) {
    let (m, t) = action.map_or((None, 0.0), |(m, t)| (Some(m), t));
    let zombie = rig.style == Style::Zombie;
    let lumber = matches!(rig.style, Style::Guardian | Style::Yeti);
    let stride = if zombie { 0.38 } else { 0.55 };
    let swing = w.sin() * stride * s;
    p.r(J::LegL, fwd(swing));
    p.r(J::LegR, fwd(-swing * if zombie { 0.6 } else { 1.0 }));
    p.r(J::ShinL, fwd(-((w + 0.9).sin().max(0.0) * 0.9 * s)));
    p.r(J::ShinR, fwd(-((w + 0.9 + PI).sin().max(0.0) * 0.9 * s)));
    let gait = travel_gait(rig);
    let busy = m.map_or(0.0, |_| envelope(t, 0.0, 0.12, 0.85, 1.0));
    // Fade the walk on its own cadence. Switching to another oscillator
    // at either action boundary makes the shoulders snap mid-stride.
    let blend = ease(s * 4.0) * (1.0 - busy);
    let cycle = w * gait.cadence;
    let lead = cycle.cos() * blend;
    // Contact phase zero is left-foot forward. Its opposite shoulder and arm
    // lead at the same time, rather than lagging the new foot path by a quarter.
    // Her arms swing a little less, carried close by the body.
    let poise = if rig.humanoid.is_some_and(|body| body.bust.is_some()) && !zombie {
        0.75
    } else {
        1.0
    };
    let arm_swing = lead * gait.arm * poise;
    let twist = lead * 0.08;
    let bob = -(cycle * 2.0).cos() * gait.bounce * blend;
    p.o(J::Lift, Vec3::Y * bob);
    p.r(
        J::Torso,
        Quat::from_rotation_y(twist) * bow(rig.hunch + 0.08 * s + breath * 0.015),
    );
    p.r(
        J::Hips,
        Quat::from_rotation_y(-lead * if lumber { 0.014 } else { 0.025 }),
    );
    if rig.humanoid.is_some_and(|body| body.bust.is_some()) && !zombie {
        // Her carriage: the pelvis tips forward a little, the chest lifts
        // against it and the head levels, the S-curve of the concept sheets.
        p.r(J::Hips, bow(0.06));
        p.r(J::Torso, bow(-0.1));
        p.r(J::Head, bow(0.04));
    }
    let carriage = carriage::resolve(rig, selection);
    if blend > 0.0 && carriage.hips != 0.0 {
        // The shoulders and head counter the pelvis without changing cadence.
        let sway = cycle.sin() * blend;
        p.r(J::Hips, Quat::from_rotation_z(carriage.hips * sway));
        p.r(J::Torso, Quat::from_rotation_z(carriage.torso * sway));
        p.r(J::Head, Quat::from_rotation_z(carriage.head * sway));
    }
    if lumber {
        let roll = -lead * 0.03;
        p.r(J::Lift, Quat::from_rotation_z(roll));
    }
    if zombie {
        // The left arm reaches over the dragging right foot. Let the
        // elbows and slack wrist follow a little behind the shoulders.
        // All walking offsets fade together as an action takes over.
        let follow = (cycle - 0.58).cos() * blend;
        p.r(
            J::ArmL,
            fwd(1.25 + breath * 0.05 + 0.29 * blend - 0.16 * lead)
                * Quat::from_rotation_z(0.1 + 0.12 * blend),
        );
        p.r(J::ForeL, fwd(0.34 * blend - 0.12 * follow));
        p.r(J::HandL, fwd(-0.48 * blend + 0.14 * follow));
        p.r(
            J::ArmR,
            fwd(1.15 - breath * 0.05 - 0.07 * blend + 0.17 * lead)
                * Quat::from_rotation_z(-0.1 - 0.09 * blend),
        );
        p.r(J::ForeR, fwd(0.12 * blend + 0.09 * follow));
        p.r(
            J::Head,
            Quat::from_rotation_z(0.25 + breath * 0.05 + 0.12 * follow),
        );
        let roll = -lead * 0.045;
        p.r(J::Lift, Quat::from_rotation_z(roll));
    } else {
        let left = RelaxedBipedArm::for_side(GripSide::Left);
        let right = RelaxedBipedArm::for_side(GripSide::Right);
        p.r(
            J::ArmL,
            fwd(-arm_swing) * Quat::from_rotation_z(left.splay + breath * 0.01),
        );
        p.r(
            J::ArmR,
            fwd(arm_swing) * Quat::from_rotation_z(right.splay - breath * 0.01),
        );
        p.r(J::ForeL, fwd(left.bend + 0.2 * s));
        p.r(J::ForeR, fwd(right.bend + 0.2 * s));
        if rig.style == Style::Phantom && blend > 0.0 {
            // Open both arms as the body passes over the planted foot.
            // The elbows trail the shoulders, like cloth in a current.
            let spread = 0.39 * blend - 0.14 * lead;
            let trail = (cycle - 0.65).cos() * blend;
            for (arm, fore, side) in [(J::ArmL, J::ForeL, 1.), (J::ArmR, J::ForeR, -1.)] {
                p.r(
                    arm,
                    Quat::from_rotation_z(side * spread) * fwd(-0.36 * blend),
                );
                p.r(fore, fwd(0.15 * trail - 0.15 * blend));
            }
        }
    }
    p.r(J::Head, bow(-rig.hunch * 0.7 + breath * 0.02));
    // At rest the weapon hangs point-down from the fist; a move takes it over.
    if !zombie {
        p.r(
            J::HandR,
            fwd(RelaxedBipedArm::for_side(GripSide::Right).wrist * (1.0 - busy)),
        );
    }
    let Some(m) = m else {
        return;
    };
    match m {
        Move::Strike => {
            // Keep the original rearward draw until the hand clears the
            // cloak. Ease it out while the swing gathers speed so the arm
            // crosses neutral before impact without snapping at the shoulder.
            let wind = ease(t / 0.38) * (1.0 - ease((t - 0.26) / 0.24));
            let hit = envelope(t, 0.28, 0.5, 0.6, 1.0);
            p.r(
                J::ArmR,
                fwd(-2.1 * wind + 1.25 * hit) * Quat::from_rotation_z(-0.3 * wind),
            );
            p.r(J::ForeR, fwd(0.9 * wind + 0.1 * hit));
            p.r(J::HandR, fwd(-0.5 * wind + 1.2 * hit));
            p.r(
                J::Torso,
                Quat::from_rotation_y(0.4 * wind - 0.35 * hit) * bow(-0.1 * wind + 0.25 * hit),
            );
            p.o(J::Lift, Vec3::new(0.0, 0.0, -0.06 * wind + 0.3 * hit));
            p.r(J::LegR, fwd(-0.3 * hit));
            p.r(J::LegL, fwd(0.45 * hit));
        }
        Move::SpectralTouch => {
            // Extend a palm while the body glides a little closer. No
            // overhead weapon draw or leg drive, and the cue timing is shared.
            let gather = envelope(t, 0.0, 0.23, 0.30, 0.43);
            let touch = spectral_reach(t);
            p.r(
                J::ArmR,
                fwd(0.87 * touch - 0.12 * gather)
                    * Quat::from_rotation_z(0.12 * touch - 0.16 * gather),
            );
            p.r(J::ForeR, fwd(0.37 * gather - 0.48 * touch));
            p.r(J::HandR, fwd(-0.25 * gather + 0.34 * touch));
            p.r(
                J::ArmL,
                fwd(-0.16 * touch) * Quat::from_rotation_z(0.22 * touch),
            );
            p.r(
                J::Torso,
                Quat::from_rotation_y(-0.11 * touch + 0.10 * gather)
                    * bow(0.12 * touch - 0.08 * gather),
            );
            p.r(J::Head, bow(0.16 * touch));
            p.o(
                J::Lift,
                Vec3::new(0.0, 0.04 * gather, 0.22 * touch - 0.05 * gather),
            );
        }
        Move::Heavy => {
            let (up, slam) = attack_phases(m, t, 0.35, 0.7);
            for (arm, fore, hand) in [(J::ArmL, J::ForeL, J::HandL), (J::ArmR, J::ForeR, J::HandR)]
            {
                p.r(arm, fwd(2.48 * up + slam));
                p.r(fore, fwd(0.22 * up));
                p.r(hand, fwd(-0.4 * up + 1.1 * slam));
            }
            p.r(J::ArmL, Quat::from_rotation_z(-0.3 * (up + slam)));
            p.r(J::ArmR, Quat::from_rotation_z(0.3 * (up + slam)));
            p.r(J::Torso, bow(-0.25 * up + 0.55 * slam));
            p.o(
                J::Lift,
                Vec3::new(0.0, 0.05 * up - 0.18 * slam, 0.25 * slam),
            );
            p.r(J::LegL, fwd(0.5 * slam));
            p.r(J::ShinL, fwd(-0.6 * slam));
            p.r(J::ShinR, fwd(-0.4 * slam));
        }
        Move::Cast(_)
        | Move::Hex
        | Move::Focus
        | Move::Gesture
        | Move::Filch
        | Move::Gaze
        | Move::Drain
        | Move::Projectile(_) => {
            hand_cue_pose(p, rig, m, t, hands, if zombie { 0.0 } else { busy }).apply_biped(p, rig);
        }
        Move::Guard(_) => {
            let k = envelope(t, 0.0, 0.2, 0.75, 1.0);
            p.o(J::Lift, Vec3::new(0.0, -0.13 * k, -0.04 * k));
            p.r(J::ArmL, fwd(1.25 * k) * Quat::from_rotation_z(-0.55 * k));
            p.r(J::ForeL, fwd(1.0 * k));
            p.r(J::ArmR, fwd(0.6 * k));
            p.r(J::ForeR, fwd(0.6 * k));
            p.r(J::Torso, bow(0.2 * k));
            p.r(J::LegL, fwd(0.45 * k));
            p.r(J::ShinL, fwd(-0.7 * k));
            p.r(J::LegR, fwd(-0.25 * k));
            p.r(J::ShinR, fwd(-0.5 * k));
        }
        Move::Thrust => {
            let (draw, lunge) = attack_phases(m, t, 0.17, 0.55);
            p.r(
                J::ArmR,
                fwd(-0.5 * draw + 1.45 * lunge) * Quat::from_rotation_z(-0.15 * draw),
            );
            p.r(J::ForeR, fwd(1.3 * draw));
            p.r(J::HandR, fwd(0.2 * draw + 1.45 * lunge));
            p.r(
                J::ArmL,
                fwd(-0.6 * lunge) * Quat::from_rotation_z(0.5 * lunge),
            );
            p.r(
                J::Torso,
                Quat::from_rotation_y(0.35 * draw - 0.45 * lunge) * bow(0.15 * lunge),
            );
            p.o(
                J::Lift,
                Vec3::new(0.0, -0.08 * lunge, -0.1 * draw + 0.45 * lunge),
            );
            p.r(J::LegL, fwd(0.75 * lunge));
            p.r(J::ShinL, fwd(-0.5 * lunge));
            p.r(J::LegR, fwd(-0.45 * lunge));
        }
        Move::Combo(other) => {
            // A backhand: the arm crosses the body, then sweeps out.
            let (arm, fore, hand, sign) = if other {
                (J::ArmL, J::ForeL, J::HandL, -1.0)
            } else {
                (J::ArmR, J::ForeR, J::HandR, 1.0)
            };
            let (cross, sweep) = attack_phases(m, t, 0.18, 0.55);
            p.r(
                arm,
                fwd(0.9 * cross + 1.1 * sweep)
                    * Quat::from_rotation_z(sign * (1.1 * cross - 0.9 * sweep)),
            );
            p.r(fore, fwd(1.1 * cross + 0.2 * sweep));
            p.r(hand, fwd(0.6 * sweep));
            p.r(
                J::Torso,
                Quat::from_rotation_y(sign * (-0.5 * cross + 0.55 * sweep)),
            );
            p.o(J::Lift, Vec3::new(0.0, -0.04 * sweep, 0.2 * sweep));
            p.r(J::LegL, fwd(0.3 * sweep));
        }
        Move::Hook => {
            // Sweep the bent arm forward from the side. Keep part of the
            // crouch through contact rather than rising under the elbow.
            let (low, rip) = attack_phases(m, t, 0.23, 0.55);
            let crouch = low + 0.67 * rip;
            p.o(J::Lift, Vec3::new(0.0, -0.18 * crouch, 0.25 * rip));
            p.r(
                J::ArmR,
                fwd(0.3 * low + 1.17 * rip) * Quat::from_rotation_z(-0.9 * low + 0.4 * rip),
            );
            p.r(J::ForeR, fwd(0.4 * low + 0.8 * rip));
            p.r(
                J::HandR,
                fwd(0.9 * low + 0.7 * rip) * Quat::from_rotation_y(1.2 * rip),
            );
            p.r(
                J::Torso,
                Quat::from_rotation_y(0.5 * low - 0.32 * rip) * bow(0.35 * crouch),
            );
            p.r(J::LegL, fwd(0.6 * crouch));
            p.r(J::ShinL, fwd(-0.9 * crouch));
            p.r(J::ShinR, fwd(-0.6 * crouch));
        }
        Move::Bash => {
            let (set, punch) = attack_phases(m, t, 0.21, 0.55);
            p.r(
                J::ArmL,
                fwd(0.8 * set + 1.45 * punch) * Quat::from_rotation_z(-0.45 * set - 0.2 * punch),
            );
            p.r(J::ForeL, fwd(1.0 * set - 0.1 * punch));
            p.r(J::ArmR, fwd(-0.6 * set));
            p.r(
                J::Torso,
                Quat::from_rotation_y(-0.3 * set + 0.3 * punch) * bow(0.25 * punch),
            );
            p.o(
                J::Lift,
                Vec3::new(0.0, -0.06 * set, -0.08 * set + 0.42 * punch),
            );
            p.r(J::LegL, fwd(0.6 * punch));
            p.r(J::LegR, fwd(-0.4 * punch));
        }
        Move::Shove => {
            let (load, drive) = attack_phases(m, t, 0.23, 0.6);
            for (arm, fore) in [(J::ArmL, J::ForeL), (J::ArmR, J::ForeR)] {
                p.r(arm, fwd(0.7 * load + 1.5 * drive));
                p.r(fore, fwd(1.3 * load - 0.2 * drive));
            }
            p.r(J::ArmL, Quat::from_rotation_z(-0.2 * drive));
            p.r(J::ArmR, Quat::from_rotation_z(0.2 * drive));
            p.r(J::Torso, bow(0.2 * load + 0.45 * drive));
            p.o(
                J::Lift,
                Vec3::new(0.0, -0.12 * load - 0.05 * drive, -0.12 * load + 0.5 * drive),
            );
            p.r(J::LegL, fwd(0.5 * load + 0.8 * drive));
            p.r(J::ShinL, fwd(-0.7 * load - 0.3 * drive));
            p.r(J::LegR, fwd(-0.6 * drive));
        }
        Move::Fear => {
            let (draw, cry) = attack_phases(m, t, 0.22, 0.75);
            p.r(
                J::ArmL,
                fwd(-0.4 * cry - 0.2 * draw) * Quat::from_rotation_z(1.3 * cry + 0.3 * draw),
            );
            p.r(
                J::ArmR,
                fwd(-0.4 * cry - 0.2 * draw) * Quat::from_rotation_z(-1.3 * cry - 0.3 * draw),
            );
            p.r(J::ForeL, fwd(0.6 * cry));
            p.r(J::ForeR, fwd(0.6 * cry));
            p.r(J::Torso, bow(0.35 * draw - 0.3 * cry));
            p.r(
                J::Head,
                bow(0.3 * draw + 0.35 * cry) * Quat::from_rotation_z((t * 40.0).sin() * 0.05 * cry),
            );
            p.o(J::Lift, Vec3::new(0.0, 0.06 * cry, 0.12 * cry));
        }
        Move::Touch(_) => {
            // Unfold the elbow as the shoulder advances. A slight arc
            // keeps the hand up between the bent and extended poses.
            let (coil, reach) = attack_phases(m, t, 0.23, 0.6);
            let arc = 0.32 * coil * reach;
            p.r(J::ArmR, fwd(0.3 * coil + 1.45 * reach + arc));
            p.r(J::ForeR, fwd(1.2 * coil));
            p.r(
                J::Torso,
                Quat::from_rotation_y(0.3 * coil - 0.25 * reach) * bow(0.2 * reach),
            );
            p.o(J::Lift, Vec3::new(0.0, 0.0, -0.08 * coil + 0.35 * reach));
            p.r(J::LegL, fwd(0.45 * reach));
        }
        Move::Step => {
            let back = envelope(t, 0.0, 0.35, 0.7, 1.0);
            // This is one guarded pickup, not a second sine lobe in recovery.
            let lift = (PI * (t / 0.35).clamp(0.0, 1.0)).sin().max(0.0);
            p.o(
                J::Lift,
                Vec3::new(0.0, 0.05 * lift - 0.08 * back, -0.4 * back),
            );
            p.r(J::LegR, fwd(-0.6 * lift));
            p.r(J::ShinR, fwd(-0.8 * lift));
            p.r(
                J::ArmL,
                fwd(1.1 * back) * Quat::from_rotation_z(-0.5 * back),
            );
            p.r(J::ForeL, fwd(0.9 * back));
            p.r(J::ArmR, fwd(0.7 * back));
            p.r(J::ForeR, fwd(0.6 * back));
            p.r(J::Torso, bow(0.15 * back));
        }
        Move::Mend => {
            // Robed casters bind/channel upright; the remaining cast lowers
            // onto a supported knee, hands working a bandage round the arm.
            let kneel = envelope(t, 0.0, 0.25, 0.8, 1.0);
            let wrap = (t * 14.0).sin() * kneel;
            let upright = rig.style == Style::Caster;
            let descent = if upright { 0.025 } else { 0.4 };
            p.o(J::Lift, Vec3::Y * (-descent * kneel));
            if !upright {
                p.r(J::LegL, fwd(1.35 * kneel));
                p.r(J::ShinL, fwd(-1.45 * kneel));
                p.r(J::LegR, fwd(-0.15 * kneel));
                p.r(J::ShinR, fwd(-1.5 * kneel));
            }
            mend_hands(p, hands, kneel, wrap);
            p.r(J::Torso, bow((if upright { 0.12 } else { 0.3 }) * kneel));
            p.r(J::Head, bow((if upright { 0.24 } else { 0.45 }) * kneel));
        }
        Move::Breath(_) | Move::Bite(_) => rogue::biped_move(p, m, t),
        Move::Jump => {
            // The arms swing back into the crouch and up through the
            // spring, ride high in flight and come forward for the landing.
            let (gather, _, tuck) = jump_profile(t);
            // Anticipate takeoff and recover through landing. Deriving arm
            // lift from sqrt(body height) creates unbounded angular speed at
            // both flight boundaries, sweeping attached items through hair.
            let before = 0.7 * envelope(t, 0.0, 0.08, 0.08, 0.20);
            let after = 0.85 * envelope(t, 0.68, 0.80, 0.84, 1.0);
            let up = envelope(t, 0.04, 0.50, 0.50, 0.96);
            for (arm, fore, side) in [(J::ArmL, J::ForeL, 1.0f32), (J::ArmR, J::ForeR, -1.0)] {
                p.r(
                    arm,
                    fwd(-0.75 * before + 2.4 * up + 0.7 * after)
                        * Quat::from_rotation_z(side * (0.18 * up + 0.1 * after)),
                );
                p.r(fore, fwd(0.3 * before + 0.35 * up + 0.5 * after));
            }
            p.r(J::Torso, bow(0.32 * gather - 0.08 * tuck));
            p.r(J::Head, bow(-0.2 * gather + 0.05 * tuck));
        }
    }
}

/// Solve an animal ankle against its contact target in the lift frame, then
/// turn the terminal foot against the actual chain so its sole stays level.
/// The two bone lengths and ankle-to-sole profile come from the original mesh.
#[allow(clippy::too_many_arguments)]
fn beast_limb(
    p: &mut Pose,
    thigh: J,
    shin: J,
    foot: J,
    body_rest: Vec3,
    hip: Vec3,
    upper: Vec3,
    lower: Vec3,
    contact: Vec3,
    bend_side: f32,
    weight: f32,
) {
    if weight <= 0.0 {
        return;
    }
    let root = p.rot[J::Lift as usize];
    let body = p.rot[J::Body as usize];
    let target = body.inverse()
        * (root.inverse() * (contact - p.off[J::Lift as usize])
            - body_rest
            - p.off[J::Body as usize])
        - hip
        - p.off[thigh as usize];
    let upper_len = upper.length();
    let lower_len = lower.length();
    let distance = target.length().clamp(
        (upper_len - lower_len).abs() + 0.001,
        upper_len + lower_len - 0.001,
    );
    let direction = target.normalize_or(Vec3::NEG_Y);
    let along =
        (upper_len * upper_len - lower_len * lower_len + distance * distance) / (2.0 * distance);
    let bend = (upper_len * upper_len - along * along).max(0.0).sqrt();
    let forward = (Vec3::Z - direction * direction.dot(Vec3::Z)).normalize_or(Vec3::X);
    let knee = direction * along + forward * bend * bend_side;
    let upper_rot = Quat::from_rotation_arc(upper.normalize(), knee.normalize());
    let lower_rot = upper_rot.inverse()
        * Quat::from_rotation_arc(lower.normalize(), (direction * distance - knee).normalize());
    if weight == 1.0 {
        p.rot[thigh as usize] = upper_rot;
        p.rot[shin as usize] = lower_rot;
        p.rot[foot as usize] = (root * body * upper_rot * lower_rot).inverse();
        return;
    }
    p.rot[thigh as usize] = p.rot[thigh as usize].slerp(upper_rot, weight);
    p.rot[shin as usize] = p.rot[shin as usize].slerp(lower_rot, weight);
    let actual = root * body * p.rot[thigh as usize] * p.rot[shin as usize];
    p.rot[foot as usize] = p.rot[foot as usize].slerp(actual.inverse(), weight);
}

fn bird_kick(action: Move) -> bool {
    matches!(action, Move::Heavy | Move::Shove | Move::Hook | Move::Bash)
}

#[allow(clippy::too_many_arguments)]
fn bird_pose(
    p: &mut Pose,
    s: f32,
    w: f32,
    breath: f32,
    m: Option<Move>,
    t: f32,
    local_legs: bool,
    idle_support: f32,
) {
    let walk = ease(s * 4.0);
    // Keep the front contact inside both bone lengths even at maximum
    // breast pitch. A shorter, quicker step suits the compact ground bird.
    let cycle = w * BIRD_GAIT_CADENCE;
    let action = m.map_or(0.0, |_| envelope(t, 0.0, 0.12, 0.86, 1.0));
    let support = walk.max(action);
    let sway = cycle.sin() * 0.026 * walk;
    let rise = (cycle * 2.0).cos() * 0.012 * walk;
    let pitch = 0.045 * walk + breath * 0.012;
    p.o(
        J::Lift,
        Vec3::new(0.025 * cycle.sin() * walk, -0.09 * support + rise, 0.0),
    );
    p.r(J::Body, Quat::from_rotation_z(sway) * bow(pitch));
    // Carry the eye line while the breast and hips transfer weight beneath it.
    // The quick, purposeful looks in idle() remain the only head twitches.
    p.r(
        J::Neck,
        bow(-pitch * 0.8) * Quat::from_rotation_z(-sway * 0.8),
    );
    p.o(J::Neck, Vec3::Y * (-rise * 0.7));
    p.r(J::Head, bow(-pitch * 0.2));
    let mut kick = 0.0;
    if let Some(m) = m {
        if m.offensive() {
            let (gather, strike) = rogue::reach_timing(m, t);
            if bird_kick(m) {
                // One foot bears the bird while the other drives out; no
                // simultaneous hop masquerading as a planted kick.
                kick = strike;
                p.o(
                    J::Lift,
                    Vec3::new(0.055 * strike, -0.025 * gather, 0.06 * strike),
                );
                p.r(J::Body, bow(-0.14 * strike + 0.08 * gather));
                p.r(J::Neck, bow(0.14 * strike));
                p.r(J::Head, bow(-0.12 * strike));
            } else {
                // Retract, then drive through the neck. Counter the dive
                // at the skull so the beak leads toward the target, not the floor.
                p.r(J::Neck, bow(-0.34 * gather + 0.95 * strike));
                p.r(J::Head, bow(0.18 * gather - 0.46 * strike));
                p.r(J::Body, bow(-0.08 * gather + 0.12 * strike));
                p.o(
                    J::Lift,
                    Vec3::new(0.0, -0.025 * gather, -0.06 * gather + 0.16 * strike),
                );
            }
        } else {
            p.r(J::Neck, bow(-0.2 * action));
            p.r(J::Body, bow(-0.07 * action));
            if m == Move::Step {
                p.o(J::Lift, Vec3::new(0.0, 0.0, -0.16 * action));
            }
        }
    }
    if !local_legs {
        return;
    }
    for (thigh, shin, foot, side, offset) in [
        (J::LegL, J::ShinL, J::FootL, 1.0, 0.0),
        (J::LegR, J::ShinR, J::FootR, -1.0, 0.5),
    ] {
        let (z, lift) = beast_step(
            cycle / TAU + offset,
            0.6,
            0.6 / (0.9 * BIRD_GAIT_CADENCE),
            0.1,
        );
        let raised = if side < 0.0 { kick } else { 0.0 };
        beast_limb(
            p,
            thigh,
            shin,
            foot,
            Vec3::Y * BirdBody::BODY_HEIGHT,
            BirdBody::hip(side),
            BirdBody::UPPER,
            BIRD_ANKLE,
            Vec3::new(
                side * BirdBody::HIP.x,
                BirdBody::ANKLE_HEIGHT + 0.002 + lift * walk + 0.28 * raised,
                BirdBody::UPPER.z + BirdBody::LOWER.z + z * walk + 0.38 * raised,
            ),
            1.0,
            support.max(idle_support),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn quad_pose(
    p: &mut Pose,
    rig: &Rig,
    s: f32,
    w: f32,
    breath: f32,
    m: Option<Move>,
    t: f32,
    local_legs: bool,
    plant: f32,
    hands: HandAvailability,
) {
    let walk = ease(s * 4.0);
    let (trot, clearance) = quadruped_step(rig, s);
    let cadence = quadruped_cadence(rig.style);
    let cycle = w * cadence;
    let stance = 0.69 - 0.12 * trot;
    let span = stance / (0.9 * cadence * rig.stride.max(0.1));
    let action = m.map_or(0.0, |_| envelope(t, 0.0, 0.12, 0.86, 1.0));
    let support = walk.max(action);
    let roll = cycle.sin() * 0.022 * walk * (1.0 - 0.6 * trot);
    let pitch = (cycle * 2.0 - 0.4).sin() * 0.016 * walk + breath * 0.008;
    let rise = (cycle * 2.0).cos() * (0.008 + 0.01 * trot) * walk;
    // Idle geometry puts every sole on the floor. The lower travelling
    // pelvis leaves room for the knee to flex through a planted full stride.
    p.o(J::Lift, Vec3::Y * (-0.113 * rig.legs * support + rise));
    p.r(J::Body, bow(pitch) * Quat::from_rotation_z(roll));
    p.r(
        J::Neck,
        bow(-pitch * 0.75 + breath * 0.008) * Quat::from_rotation_z(-roll * 0.65),
    );
    p.r(J::Snout, bow(-breath * 0.008));
    // A loose tail follows the gait with a delay, rather than leading the body.
    p.r(
        J::Tail,
        Quat::from_rotation_y((cycle - 0.7).sin() * 0.12 * walk + breath * 0.035),
    );
    if rig.plan == Plan::Centaur {
        p.r(
            J::Torso,
            bow(-pitch * 0.85) * Quat::from_rotation_z(-roll * 0.85),
        );
        p.r(J::Head, bow(pitch * 0.2));
        p.r(
            J::ArmL,
            fwd(-cycle.sin() * 0.12 * walk) * Quat::from_rotation_z(0.08),
        );
        p.r(J::ArmR, fwd(0.35) * Quat::from_rotation_z(-0.08));
        p.r(J::ForeR, fwd(0.75));
    }
    let mut rear = 0.0;
    let mut stamp = 0.0;
    if rig.style.rogue_beast() {
        rogue::beast_pose(p, rig, breath, m, t, walk, cycle);
    } else if let Some(m) = m {
        let hit = m.impact();
        let gather = envelope(t, 0.0, hit * 0.55, hit - 0.1, hit);
        let strike = envelope(t, hit - 0.07, hit, hit + 0.06, 1.0);
        if rig.has_hand_cues() && m.uses_hand_cue() {
            p.r(J::Body, bow(-0.035 * action));
            p.r(J::Neck, bow(-0.14 * action));
            // The rider's existing right carry does not use the biped
            // point-down wrist blend. The four-foot support stays here.
            hand_cue_pose(p, rig, m, t, hands, 0.0);
        } else if !m.offensive() {
            p.r(J::Body, bow(-0.035 * action));
            p.r(J::Neck, bow(-0.14 * action));
            if m == Move::Step {
                p.o(J::Lift, Vec3::new(0.0, 0.0, -0.14 * action));
            }
            p.r(J::ArmL, fwd(0.65 * action));
        } else if rig.plan == Plan::Centaur {
            p.r(J::ArmR, fwd(-0.55 * gather + 0.9 * strike));
            p.r(J::ForeR, fwd(-0.5 * strike));
            p.r(
                J::Torso,
                Quat::from_rotation_y(0.27 * gather - 0.22 * strike) * bow(0.13 * strike),
            );
            p.r(J::ArmL, fwd(0.22 * gather - 0.12 * strike));
            // The modeled spear follows the grip's +Z axis. Keep the arm's
            // reach, but counter its rise so the point, not the shaft, leads.
            let aim = envelope(t, hit * 0.4, hit, hit + 0.11, 0.95);
            if aim > 0.0 {
                let grip = [J::Body, J::Torso, J::ArmR, J::ForeR]
                    .into_iter()
                    .fold(Quat::IDENTITY, |frame, joint| frame * p.rot[joint as usize]);
                // From the right-hand carry, meet the target slightly inward
                // and downward without driving the shaft through the chest.
                let toward = Vec3::new(0.10, -0.10, 1.0).normalize();
                let wrist = Quat::from_rotation_arc(Vec3::Z, grip.inverse() * toward);
                p.r(J::CentaurSpear, Quat::IDENTITY.slerp(wrist, aim));
            }
            p.o(
                J::Lift,
                Vec3::new(0.0, -0.025 * gather, -0.055 * gather + 0.16 * strike),
            );
        } else if matches!(m, Move::Heavy | Move::Bash | Move::Shove) {
            // Hoof strike: the haunches load before the forequarters rise.
            // Each front limb follows a deliberate arc, never a sine-wave paw.
            rear = gather;
            stamp = strike;
            p.r(J::Body, bow(-0.38 * rear + 0.07 * stamp));
            p.o(
                J::Lift,
                Vec3::new(0.0, 0.1 * rear - 0.035 * stamp, -0.13 * rear + 0.1 * stamp),
            );
            p.r(J::Neck, bow(0.17 * rear - 0.06 * stamp));
        } else {
            // A unicorn aims its horn. Equines without a horn reach to bite;
            // neither needs to rear up for every ordinary attack.
            let horn = rig.style == Style::Unicorn;
            p.r(
                J::Neck,
                bow(-0.13 * gather + if horn { 0.54 } else { 0.29 } * strike),
            );
            p.r(J::Snout, bow(if horn { 0.19 } else { 0.06 } * strike));
            p.r(J::Body, bow(0.045 * strike));
            p.o(
                J::Lift,
                Vec3::new(0.0, -0.025 * gather, -0.075 * gather + 0.19 * strike),
            );
        }
    }
    // Don't sample four foot trajectories or solve any chains at rest.
    // The reaction has its own crouch, independent of travelling height.
    let support = support.max(plant);
    if !local_legs || support == 0.0 {
        return;
    }
    for (thigh, shin, hoof, offset, front, side) in [
        (J::FL, J::FLs, J::HoofFL, 0.0, true, 1.0),
        (J::FR, J::FRs, J::HoofFR, 0.5, true, -1.0),
        // Touchdowns run LF, RH, RF, LH in the walk; the diagonal pairs
        // converge continuously as the gait becomes a collected trot.
        (J::BL, J::BLs, J::HoofBL, 0.25 + 0.25 * trot, false, 1.0),
        (J::BR, J::BRs, J::HoofBR, -0.25 + 0.25 * trot, false, -1.0),
    ] {
        if !rig.supports(hoof) {
            continue;
        }
        let (z, lift) = beast_step(cycle / TAU + offset, stance, span, clearance);
        let hip = rig.rest[thigh as usize];
        let lead = if front {
            rear * 0.24 + stamp * 0.08
        } else {
            0.0
        };
        let raised = if front { rear * 0.32 } else { 0.0 };
        beast_limb(
            p,
            thigh,
            shin,
            hoof,
            rig.rest[J::Body as usize],
            hip,
            rig.rest[shin as usize],
            rig.rest[hoof as usize],
            Vec3::new(
                hip.x + rig.rest[shin as usize].x + rig.rest[hoof as usize].x + side * 0.012 * rear,
                // The swept horn wall sits below the shallow inner sole.
                rig.ankle_floor + lift * walk + raised * rig.legs,
                hip.z + rig.rest[shin as usize].z + rig.rest[hoof as usize].z + z * walk + lead,
            ),
            rig.support_bend(shin, hoof, if front { 1.0 } else { -1.0 }),
            support,
        );
    }
}

/// Keep the extended lunge and its planted footing as the beast starts to
/// fall. A recently transferred step still owns its first few frames, so
/// don't reconstruct those feet from the action pose.
fn release_quadruped_lunge(p: &mut Pose, rig: &Rig, a: &Anim) {
    let Some((entry, motion, phase, fall)) = rogue::impact_fall_entry(a, 0.22) else {
        return;
    };
    if !matches!(
        (rig.style, motion),
        (Style::Aquator, Move::Touch(Accent::Amber)) | (Style::Xeroc, Move::Shove)
    ) || (entry.speed > 0.02 && phase * motion.duration() < STRIKE_ENTRY_RELEASE_SECS)
    {
        return;
    }
    let mut live = Pose::new();
    quad_pose(
        &mut live,
        rig,
        entry.speed,
        a.walk,
        (entry.started_at * 1.8 + a.seed).sin(),
        Some(motion),
        phase,
        true,
        0.,
        a.hands(rig),
    );
    for (index, rot) in p.rot.iter_mut().enumerate() {
        *rot = live.rot[index].slerp(*rot, fall);
        p.off[index] = live.off[index].lerp(p.off[index], fall);
    }
    p.death_entry_authored = true;
}

fn death_pose(p: &mut Pose, rig: &Rig, d: f32, seed: f32) {
    let side = if seed > 5.0 { 1.0 } else { -1.0 };
    // A little variety from the seed, so no two bodies lie quite alike.
    let v = |k: u32| rand(u64::from(seed.to_bits()), k) - 0.5;
    match rig.plan {
        Plan::Biped => {
            // Crumpled onto the back: tipped over along the rig's x axis and
            // rolled face-up, flat to the floor.
            let rear_platform = rig.joint(J::Crawl0).is_some();
            // A humanoid torso carried by an articulated rear platform
            // falls across that platform's flank. Turning the entire
            // assembly face-up would point the abdomen into the floor.
            let roll = Quat::from_rotation_z(side * FRAC_PI_2 * d);
            p.rot[J::Lift as usize] = if rear_platform {
                roll
            } else {
                roll * Quat::from_rotation_y(side * FRAC_PI_2 * d) * Quat::from_rotation_x(0.08 * d)
            };
            p.off[J::Lift as usize] = Vec3::new(side * 0.86 * d, 0.1 * d, 0.0);
            // Arms flung loose to the floor, elbows soft. Release the
            // persistent living carriage before applying the death shape.
            release_biped_carriage(p, rig, d);
            p.r(
                J::ArmL,
                Quat::from_rotation_z((0.85 + v(1)) * d) * fwd(-0.35 * d),
            );
            p.r(
                J::ArmR,
                Quat::from_rotation_z(-(0.55 + v(2)) * d) * fwd(-0.35 * d),
            );
            // Twisted so the elbows fold along the floor, not up off it.
            p.r(
                J::ForeL,
                Quat::from_rotation_y(-FRAC_PI_2 * d) * fwd((0.45 + v(3) * 0.5) * d),
            );
            p.r(
                J::ForeR,
                Quat::from_rotation_y(FRAC_PI_2 * d) * fwd((0.7 + v(4) * 0.5) * d),
            );
            p.r(J::HandL, fwd(-0.4 * d));
            p.r(J::HandR, fwd(-0.4 * d));
            // Legs splayed, one knee fallen outward.
            p.r(
                J::LegL,
                Quat::from_rotation_z(0.22 * d)
                    * Quat::from_rotation_y(0.5 * d)
                    * fwd((0.35 + v(5) * 0.3) * d),
            );
            p.r(J::ShinL, fwd(-0.55 * d));
            p.r(
                J::LegR,
                Quat::from_rotation_z(-0.12 * d) * Quat::from_rotation_y(-0.25 * d),
            );
            p.r(J::ShinR, fwd(-0.12 * d));
            p.r(
                J::Torso,
                Quat::from_rotation_y((if rear_platform { FRAC_PI_2 } else { 0.15 }) * side * d)
                    * bow(-0.08 * d),
            );
            // The head lolls to one side.
            p.r(
                J::Head,
                Quat::from_rotation_y(side * 1.0 * d) * bow(-0.3 * d),
            );
        }
        Plan::Centaur => {
            p.rot[J::Lift as usize] = Quat::from_rotation_z(side * FRAC_PI_2 * d);
            p.off[J::Lift as usize] = Vec3::new(side * 0.72 * d, rig.girth * d, 0.0);
            limp_legs(p, side, d);
            // The horse is already on its side. Turn the human chest face-up
            // around its own long axis; an additional sideways torso roll
            // would drive its shoulders and head beneath the floor.
            p.r(J::Torso, Quat::from_rotation_y(side * FRAC_PI_2 * d));
            // The generated forearm's forward belly, smooth-union allowance,
            // and Storybook mesh scale bound its floor support. Derive the
            // shoulder-to-elbow drop from each rig's actual upper-arm length.
            let arm_support = (0.056 * 1.05 + 0.004 + 0.03 * 0.25) * 1.12 + 0.006;
            for (arm, fore, spread) in [(J::ArmL, J::ForeL, 0.55), (J::ArmR, J::ForeR, -0.55)] {
                // At the settled quarter-roll, body/torso x and arm z are
                // vertical. The body's small x-axis slump preserves them.
                let shoulder_height = rig.girth
                    + side * (rig.rest[J::Body as usize].x + rig.rest[J::Torso as usize].x)
                    + rig.rest[arm as usize].z;
                let length = rig.rest[fore as usize].length().max(0.001);
                let drop = ((shoulder_height - arm_support) / length)
                    .clamp(-0.9, 0.9)
                    .asin();
                let upper = Quat::from_rotation_z(spread) * bow(drop);
                // Replace the living weapon aim, including its elbow bend.
                // Counter-rotate the forearm so it rests along the floor.
                p.rot[arm as usize] = p.rot[arm as usize].slerp(upper, d);
                p.rot[fore as usize] = p.rot[fore as usize].slerp(bow(-drop), d);
            }
            // The spear's attachment turns its shaft across the grip. Relax
            // the wrist by the same quarter-turn to lay it beside the hand.
            p.rot[J::HandR as usize] = p.rot[J::HandR as usize].slerp(fwd(FRAC_PI_2), d);
            p.r(
                J::Head,
                Quat::from_rotation_y(side * 1.2 * d) * bow(0.4 * d),
            );
        }
        Plan::Quadruped => {
            // Fallen on its side: the body lies at its own girth above the
            // floor, close beside the spot where it stood.
            let height = rig.rest[J::Body as usize].y;
            p.rot[J::Lift as usize] = Quat::from_rotation_z(side * FRAC_PI_2 * d);
            p.off[J::Lift as usize] = Vec3::new(side * height * 0.715 * d, rig.girth * d, 0.0);
            limp_legs(p, side, d);
            rogue::death(p, rig, d, side);
            // Neck stretched out along the ground, head resting on it.
            p.r(
                J::Neck,
                bow(1.05 * d) * Quat::from_rotation_z(-side * 0.15 * d),
            );
            p.r(J::Snout, bow(-0.3 * d));
            rogue::settle_winged_beast_head(p, rig.style, d, side);
            settle_equine_head(p, rig, d, side);
            rogue::fallen_quadruped_tail(p, rig.style, d, side);
        }
        Plan::Bird if rig.style.flies() => rogue::death(p, rig, d, side),
        Plan::Rooted if rig.model == CreatureModel::Tentacle => {}
        Plan::Rooted => rogue::death(p, rig, d, side),
        Plan::Bird => {
            p.rot[J::Lift as usize] = Quat::from_rotation_z(side * 1.5 * d);
            // Rest on the outer feather layer, not on the bare body shell.
            p.off[J::Lift as usize] = Vec3::new(side * 0.62 * d, 0.234 * d, 0.0);
            // Long legs sprawl; let the neck follow the torso toward the floor.
            p.r(
                J::LegL,
                fwd(0.6 * d) * Quat::from_rotation_z(-side * 0.35 * d),
            );
            p.r(J::ShinL, fwd(-0.2 * d));
            p.r(
                J::LegR,
                fwd(-0.2 * d) * Quat::from_rotation_z(-side * 0.1 * d),
            );
            p.r(J::ShinR, fwd(-0.5 * d));
            p.r(
                J::Neck,
                bow(1.25 * d) * Quat::from_rotation_z(side * 0.27 * d),
            );
            p.r(J::Head, bow(-0.4 * d));
        }
        Plan::Marker => {
            p.rot[J::Lift as usize] = Quat::from_rotation_z(side * FRAC_PI_2 * d);
            p.off[J::Lift as usize] = Vec3::new(side * 0.5 * d, 0.36 * d, 0.0);
        }
        Plan::Arthropod | Plan::Serpent | Plan::Floater => {}
    }
}

/// Let the neck give as the barrel comes to rest. The skull rotates
/// back independently so an equine settles on its cheek, not its ears
/// or the Unicorn's horn.
fn settle_equine_head(p: &mut Pose, rig: &Rig, fall: f32, side: f32) {
    if !matches!(rig.style, Style::Horse | Style::Quagga | Style::Unicorn) {
        return;
    }
    let settle = ease((fall - 0.25) / 0.75) * side;
    // A broader barrel keeps the neck joint higher on a sideways fall.
    let lean = 0.54 + 2.2 * (rig.girth - 0.32);
    let counter = if rig.style == Style::Unicorn {
        lean - 0.37
    } else {
        0.08
    };
    p.r(J::Neck, Quat::from_rotation_z(settle * lean));
    p.r(J::Snout, Quat::from_rotation_z(-settle * counter));
}

/// Four legs gone slack: the forelegs reach, the hind legs trail, and the
/// legs on top sag down toward the floor.
fn limp_legs(p: &mut Pose, side: f32, d: f32) {
    let sag = |left: bool| {
        if (side > 0.0) == left {
            -side * 0.35
        } else {
            -side * 0.08
        }
    };
    p.r(J::FL, Quat::from_rotation_z(sag(true) * d) * fwd(0.55 * d));
    p.r(J::FR, Quat::from_rotation_z(sag(false) * d) * fwd(0.3 * d));
    p.r(J::BL, Quat::from_rotation_z(sag(true) * d) * fwd(-0.35 * d));
    p.r(
        J::BR,
        Quat::from_rotation_z(sag(false) * d) * fwd(-0.55 * d),
    );
    for shin in [J::FLs, J::FRs, J::BLs, J::BRs] {
        p.r(shin, fwd(-0.18 * d));
    }
    p.r(J::Body, Quat::from_rotation_x(0.05 * d));
}

/// Ground the settled crystal core using its generated shard sections. The
/// circumscribed ring is a conservative bound for each six-sided section;
/// unlike a sphere bound it stays close to the visibly supporting shard.
fn settled_ice_height(rotation: Quat) -> f32 {
    let mut bottom = -0.24f32;
    for k in 0..9 {
        let a = k as f32 * TAU / 9.0;
        let direction = Vec3::new(a.cos(), (k as f32 * 1.3).sin() * 0.8, a.sin()).normalize();
        let axis = rotation * direction;
        let tip = 0.3 + rand(k as u64, 3) * 0.15;
        let width = 0.055 + 0.025 * rand(19, k);
        let radial_y = (1.0 - axis.y * axis.y).max(0.0).sqrt();
        for (along, radius) in [
            (0.06, width * 0.55),
            (0.06 + (tip - 0.06) * 0.68, width),
            (0.06 + (tip - 0.06) * 0.9, width * 0.3),
            (tip, 0.0),
        ] {
            bottom = bottom.min(axis.y * along - radius * radial_y);
        }
    }
    -bottom * 0.65 + 0.006
}

/// Snakes and floaters place their pieces along paths rather than joints.
fn place_segments(
    rig: &Rig,
    a: &Anim,
    pose: &Pose,
    joints: &mut Query<&mut Transform, Without<Rig>>,
) {
    let (m, t) = a
        .action
        .filter(|_| a.dead.is_none())
        .map_or((None, 0.0), |(m, t)| (Some(m), t));
    let d = ease(a.death_fall());
    let alive = 1.0 - d;
    let (gag, fun) = a
        .trick
        .map_or((0, 0.0), |frame| (frame.gag, frame.weight()));
    let spring = if gag == 0 { fun } else { 0.0 };
    let attack_weights = |motion: Move, phase: f32| {
        let (gather, strike, active) = rogue::timing(motion, phase);
        if motion.offensive() {
            (gather, strike, active)
        } else {
            (gather, 0.0, 0.0)
        }
    };
    let (_, strike, attack) = m.map_or((0.0, 0.0, 0.0), |motion| attack_weights(motion, t));
    if rogue::place(rig, a, gag, fun, joints) {
        return;
    }
    match rig.plan {
        Plan::Serpent => {
            let n = rig.segments.len().min(SNAKE);
            if n == 0 {
                return;
            }
            // Release the last rendered bite into the fall. Clearing the
            // cancelled action immediately must not teleport the whole spine
            // out of its lunge, even during the live corridor-facing pre-roll.
            let (cue, keep) = match (a.dead, a.death_entry) {
                (Some(_), Some(entry)) => {
                    (entry.action, 1.0 - ease((a.time - entry.started_at) / 0.22))
                }
                _ => (m.map(|motion| (motion, t)), 1.0),
            };
            // Lead with the neck. Keep the fangs extended into the approach
            // and close the jaws on the original impact beat.
            let (gather, strike, open) = cue.map_or((0.0, 0.0, 0.0), |(motion, phase)| {
                if matches!(motion, Move::Strike | Move::Bite(_)) {
                    let (coil, reach) = rogue::reach_timing(motion, phase);
                    let hit = motion.impact();
                    let gape = envelope(phase, 0.0, hit * 0.5, hit - 0.125, hit);
                    (coil * keep, reach * keep, gape * keep)
                } else {
                    let (coil, reach, _) = attack_weights(motion, phase);
                    (
                        coil * keep,
                        reach * keep,
                        coil * keep * (1.0 - reach * keep),
                    )
                }
            });
            // Keep the rattle on the existing drive-to-idle blend; starting
            // a death during a lunge must not pop it back to full height.
            let stopped = 1.0 - ease(a.speed * 4.0);
            let still = stopped * a.rest;
            let calm = still * f32::from(u8::from(a.dead.is_none() && !a.quiet));
            let rattler = rig.style == Style::Rattlesnake;
            let rear_weight = a.dead.map_or(calm, |phase| {
                if rattler || a.quiet {
                    0.0
                } else {
                    // The ordinary Snake may already be reared when it
                    // dies. Hand that lift off to the fall briefly rather
                    // than dropping the neck before the first authored beat.
                    let elapsed = phase.max(0.0) * a.death_motion.duration();
                    stopped * a.rest * (1.0 - ease(elapsed / 0.20))
                }
            });
            let rear = every(a.time + a.seed * 3.7, 8.0, 3.0, 6.5) * rear_weight;
            // Default rest keeps the whole animal extended and readable.
            // Head and rattle lift gently above the same continuous body path.
            let warning = if rattler { still } else { 0.0 };
            let idle_rise = 0.19 * rear + SNAKE_WARNING_LIFT * warning;
            let bite_rise = 0.24 * gather + 0.13 * strike;
            // Transfer support rather than stacking the idle rise onto
            // the established apex of the attack pose.
            let (brace, flourish) = a
                .dead
                .map_or((0.0, 0.0), |phase| a.death_motion.beats(phase));
            let raised = idle_rise.max(bite_rise) + 0.18 * brace + 0.30 * flourish;
            let path = SnakeLivePath {
                wave: a.walk * 2.2 + a.seed,
                speed: a.speed,
                neck_lift: raised,
                warning,
                calm,
                idle_phase: a.time * 0.9 + a.seed,
                gather,
                strike,
            };
            let mut settled = Vec3::new(0.0, snake_ground_height(0, 2.6, rig.style), 0.6);
            let mut points = [Vec3::ZERO; SNAKE];
            for (i, (point, live)) in points.iter_mut().zip(path.points(rig.style, n)).enumerate() {
                let f = i as f32;
                if i > 0 {
                    let fall_yaw = (f * 0.38 + a.seed * 0.2).sin() * 0.48;
                    let fall_dy = snake_ground_height(i, 2.6, rig.style) - settled.y;
                    settled += snake_link(fall_dy, fall_yaw);
                }
                let mut at = live.lerp(settled, d);
                // An ellipse rolling between its upright and settled support
                // heights can be widest mid-roll. Use its instantaneous
                // support rather than interpolating two endpoint clearances.
                if a.dead.is_some() {
                    at.y = at.y.max(snake_ground_height(i, d * 2.6, rig.style));
                }
                if spring > 0.0 {
                    // The optional long-idle gag winds into a continuous helix,
                    // with approximately the same spacing as the resting body.
                    let turn = f * 0.48;
                    let bounce = (a.time * 7.0).sin().abs() * 0.1;
                    let coil = Vec3::new(
                        turn.cos() * 0.13,
                        0.46 - f * 0.02 + bounce * (1.0 - f / n as f32),
                        turn.sin() * 0.13,
                    );
                    at = at.lerp(coil, spring);
                }
                *point = at;
            }
            // Keep the last warning movement on the existing rest decay,
            // even when the death cue immediately disables idle body motion.
            let warning_buzz = if a.quiet { 0.0 } else { still * 0.6 };
            for (i, e) in rig.segments.iter().take(n).enumerate() {
                let before = points[i.saturating_sub(1)];
                let after = points[(i + 1).min(n - 1)];
                let tangent = before - after;
                // The skull's support envelope assumes a level forward axis,
                // including when it rolls onto its side. The neck follows the
                // slope from that wider skull down to the narrower bands.
                let direction = if i == 0 {
                    tangent.with_y(0.0).normalize_or(Vec3::Z)
                } else {
                    tangent.normalize_or(Vec3::Z)
                };
                // The rattle buzzes as a warning, at rest and when it strikes.
                let shake = if rattler && i + 3 >= n {
                    let buzz = ((warning_buzz + gather) * alive).min(1.0);
                    Quat::from_rotation_y((a.time * 42.0 + i as f32).sin() * 0.35 * buzz)
                } else {
                    Quat::IDENTITY
                };
                if let Ok(mut transform) = joints.get_mut(*e) {
                    transform.translation = points[i];
                    transform.rotation = Quat::from_rotation_arc(Vec3::Z, direction)
                        * Quat::from_rotation_z(d * 2.6)
                        * shake;
                }
            }
            let gape = 0.90 * open * alive;
            if let Some(jaw) = rig.joint(J::Jaw) {
                if let Ok(mut transform) = joints.get_mut(jaw) {
                    transform.rotation = bow(gape);
                }
            }
            if let Some(fangs) = rig.joint(J::Fangs) {
                if let Ok(mut transform) = joints.get_mut(fangs) {
                    // Hinged fangs fold forward along the palate as the mouth
                    // closes, rather than cutting through the lower jaw.
                    transform.rotation = snake_fang_rotation(gape);
                }
            }
            if let Some(tongue) = rig.joint(J::Snout) {
                if let Ok(mut transform) = joints.get_mut(tongue) {
                    let cycle = (a.time * 0.45 + a.seed).rem_euclid(1.0);
                    let flick = if cycle < 0.12 {
                        (cycle / 0.12 * TAU).sin().powi(2)
                    } else {
                        0.0
                    };
                    // Taste the air at rest, but keep the tongue behind
                    // the jaw while the fangs lead the bite.
                    let out = flick * (1.0 - attack) * alive;
                    transform.scale = Vec3::new(1.0, 1.0, out.max(0.01));
                }
            }
        }
        Plan::Floater => {
            let ice = rig.style == Style::Ice;
            let phase = a.time + a.seed * 2.7;
            let hover = if ice {
                (phase * 1.3).sin() * 0.025
            } else {
                (phase * 1.8).sin() * 0.055
            };
            const FREEZE: Move = Move::Touch(Accent::Travel);
            // The live action is cleared on death. Release the last reaching
            // posture and its aura while starting the original fall.
            let ice_entry = if ice {
                rogue::touch_fall_entry(a, Accent::Travel)
            } else {
                None
            };
            let (cue, keep) = ice_entry
                .map_or((m.map(|motion| (motion, t)), 1.0), |(_, phase, fall)| {
                    (Some((FREEZE, phase)), 1.0 - fall)
                });
            let freezing_touch = ice && matches!(cue, Some((FREEZE, _)));
            let (flare, gather, reach) = cue.map_or((0.0, 0.0, 0.0), |(motion, phase)| {
                let hit = motion.impact();
                let flare = envelope(phase, 0.0, hit * 0.8, hit + 0.04, 1.0) * keep;
                let gather = attack_weights(motion, phase).0 * keep;
                let reach = if freezing_touch {
                    envelope(phase, hit - 0.16, hit, hit + 0.06, 0.88) * keep
                } else {
                    0.0
                };
                (flare, gather, reach)
            });
            // The rare dramatic death has one last surge before the same
            // extinguishing/scattering pose. Reuse the existing core, aura
            // and flame charge rather than replaying a gameplay effect.
            let last_surge = a
                .dead
                .map_or(0.0, |phase| 2.0 * a.death_motion.beats(phase).1);
            let flare = flare.max(last_surge);
            // The core braces instead of lunging with the reaching fan.
            let body_strike = if freezing_touch { 0.34 * reach } else { strike };
            let live_core = Vec3::new(
                (phase * 0.55).sin() * 0.015 * (1.0 - a.speed),
                FLOATER_HOVER + hover - 0.035 * gather,
                -0.04 * a.speed - 0.065 * gather + 0.25 * body_strike,
            );
            let fallen_rotation =
                Quat::from_rotation_y(a.seed * 0.4) * Quat::from_rotation_z(0.9) * bow(0.2);
            let eye = rig.model == CreatureModel::MagicEye;
            let fallen = Vec3::new(
                0.0,
                if eye {
                    0.43
                } else if ice {
                    settled_ice_height(fallen_rotation)
                } else {
                    0.055
                },
                0.0,
            );
            if let Some(core) = rig.joint(J::Core) {
                if let Ok(mut transform) = joints.get_mut(core) {
                    transform.translation = live_core.lerp(fallen, d);
                    // Ice keeps its mass and a readable face; fire breathes
                    // upward. Neither spins its eyes away from its target.
                    let pulse = if ice {
                        0.0
                    } else {
                        (phase * 3.6).sin() * 0.025
                    };
                    let charge = 1.0 + if ice { 0.08 } else { 0.16 } * flare;
                    let live_scale =
                        Vec3::new(1.0 - pulse * 0.5, 1.0 + pulse, 1.0 - pulse * 0.5) * charge;
                    transform.scale = live_scale.lerp(
                        Vec3::splat(if eye {
                            0.94
                        } else if ice {
                            0.65
                        } else {
                            0.06
                        }),
                        d,
                    );
                    let live_rotation = Quat::from_rotation_y((phase * 0.6).sin() * 0.08)
                        * bow(0.1 * a.speed - 0.14 * gather + 0.18 * body_strike)
                        * Quat::from_rotation_z(
                            (phase * 0.8).sin() * if ice { 0.035 } else { 0.06 },
                        );
                    transform.rotation = live_rotation.slerp(fallen_rotation, d);
                    // The Eye banks and drives its entire core into a strike.
                    // Compose the gesture after the shared hover path.
                    if eye {
                        transform.translation += pose.off[J::Core as usize];
                        transform.rotation *= pose.rot[J::Core as usize];
                    }
                }
            }
            for (j, side) in [(J::ArmL, 1.0f32), (J::ArmR, -1.0)] {
                if let Some(e) = rig.joint(j) {
                    if let Ok(mut transform) = joints.get_mut(e) {
                        let lag = (phase * 1.3 - 0.55 + side * 0.25).sin() * 0.035;
                        let (offset, live_rotation) = if freezing_touch {
                            rogue::ice_touch_fan(side, lag, gather, reach)
                        } else {
                            (
                                Vec3::ZERO,
                                Quat::from_rotation_y(-side * 0.22 * strike)
                                    * Quat::from_rotation_z(side * (lag + 0.28 * flare)),
                            )
                        };
                        // The broken shard fans lie out to either side of
                        // the core, supported at their broad roots. Cancel
                        // the core's fall rotation so neither arm is buried.
                        let ground_rotation =
                            fallen_rotation.inverse() * Quat::from_rotation_z(side * FRAC_PI_2);
                        let ground_at = fallen_rotation.inverse()
                            * Vec3::new(side * 0.42, (0.025 - fallen.y) / 0.65, 0.06);
                        transform.translation = (rig.rest[j as usize] + offset).lerp(ground_at, d);
                        transform.rotation = live_rotation.slerp(ground_rotation, d);
                    }
                }
            }
            if let Some(flames) = &rig.wisp_flames {
                for (i, &flame) in flames.iter().enumerate() {
                    if let Ok(mut transform) = joints.get_mut(flame) {
                        *transform = wisp_flame_pose(phase, i, alive, flare);
                    }
                }
            }
            let count = rig.segments.len().max(1) as f32;
            for (i, e) in rig.segments.iter().enumerate() {
                let (at, size) = floater_mote(ice, live_core, phase, flare, i as f32, count);
                if let Ok(mut transform) = joints.get_mut(*e) {
                    transform.translation = at.lerp(fallen, d);
                    transform.scale = Vec3::splat(size * alive);
                }
            }
            fall_contact::fit_floater_core(rig, joints, d);
        }
        _ => {}
    }
}

/// How quickly soft flesh springs back, and how its motion dies away.
const SOFT_STIFFNESS: f32 = 420.0;
const SOFT_DAMPING: f32 = 10.0;
/// The furthest a soft region strays from rest, in model units.
const SOFT_REACH: f32 = 0.02;

/// Velocities are averages over intervals. Their midpoints are half the
/// sum of the intervals apart, even when the display cadence varies.
fn sample_acceleration(
    history: &mut Option<crate::props::SoftSample>,
    position: Vec3,
    interval: f32,
) -> Vec3 {
    let mut sample = crate::props::SoftSample {
        position,
        velocity: Vec3::ZERO,
        interval: 0.0,
    };
    let mut acceleration = Vec3::ZERO;
    if let Some(last) = history.filter(|_| interval > 0.0) {
        sample.interval = interval;
        sample.velocity = (position - last.position) / interval;
        if last.interval > 0.0 {
            acceleration = (sample.velocity - last.velocity) * (2.0 / (interval + last.interval));
        }
    }
    *history = Some(sample);
    acceleration
}

/// Live Update reads the previous frame's global transforms. Review playback
/// propagates transforms before this system, so its sample is already current.
pub fn soften<const PROPAGATED: bool>(
    time: Res<Time>,
    mut previous_dt: Local<f32>,
    mut resumed: RemovedComponents<Parked>,
    frames: Query<&GlobalTransform>,
    parents: Query<&ChildOf>,
    owners: Query<(&Anim, Has<Parked>)>,
    mut bones: Query<(&mut crate::props::SoftBone, &mut Transform, &ChildOf)>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let sample_dt = if PROPAGATED {
        dt
    } else {
        std::mem::replace(&mut *previous_dt, dt)
    };
    let waking: Vec<_> = resumed.read().collect();
    let dt = dt.min(0.05);
    'bones: for (mut bone, mut transform, parent) in &mut bones {
        // Resolve ownership after asynchronous model transfer. Corpses still
        // respond passively. Parked frames and the stale transform on wake
        // must never feed a discontinuity into the spring.
        let mut ancestor = parent.parent();
        let breathing = loop {
            if let Ok((owner, parked)) = owners.get(ancestor) {
                if parked || waking.contains(&ancestor) {
                    if bone.history.is_some() {
                        bone.history = None;
                        bone.offset = Vec3::ZERO;
                        bone.velocity = Vec3::ZERO;
                    }
                    if !parked {
                        transform.translation = bone.rest;
                    }
                    continue 'bones;
                }
                break owner.dead.is_none();
            }
            let Ok(parent) = parents.get(ancestor) else {
                break true;
            };
            ancestor = parent.parent();
        };
        let Ok(frame) = frames.get(parent.parent()) else {
            continue;
        };
        let world = frame.transform_point(bone.rest);
        let accel = sample_acceleration(&mut bone.history, world, sample_dt);
        // Teleports and spawns are not motion the flesh should answer.
        let accel = accel.clamp_length_max(40.0);
        let (scale, rotation, _) = frame.to_scale_rotation_translation();
        let local = (rotation.inverse() * accel) / scale.max(Vec3::splat(1e-3));
        let steps = 4;
        let h = dt / steps as f32;
        for _ in 0..steps {
            let a = -SOFT_STIFFNESS * bone.offset - SOFT_DAMPING * bone.velocity - local;
            bone.velocity += a * h;
            let next = bone.offset + bone.velocity * h;
            bone.offset = next.clamp_length_max(SOFT_REACH);
        }
        // A slow breath lifts a chest a little forward and up, each body on
        // its own rhythm.
        let phase = parent.parent().index_u32() as f32 * 1.37;
        let breath = if breathing {
            (time.elapsed_secs() * 1.7 + phase).sin() * bone.breath
        } else {
            0.0
        };
        transform.translation =
            bone.rest + bone.offset * bone.give + Vec3::new(0.0, 0.0022, 0.0014) * breath;
    }
}

#[cfg(test)]
mod support_tests {
    use super::*;
    use crate::creatures::rogue_tests::spawn_one;

    #[test]
    fn lap_entry_and_release_respect_pose_gates() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Quagga, 7));
        let lift = J::Lift as usize;
        let mut a = Anim::new(7, Vec3::ZERO);
        a.time = 2.75;
        a.antic = Some(2);
        let faint = pose(&rig, &mut a, 0.001, 1.0 / 60.0, false, false);
        assert!(faint.off[lift].length() < 0.002);
        assert!(faint.rot[lift].angle_between(Quat::IDENTITY) < 0.001);
        a.snap(Vec3::ZERO);
        let active = pose(&rig, &mut a, 1.0, 0.016, false, false);
        assert!(active.off[lift].length() > 1.1);
        let held = pose(&rig, &mut a, 0.0, 0.0, false, false);
        assert_eq!(active.off, held.off);
        assert_eq!(active.rot, held.rot);
        let moving = pose(&rig, &mut a, 1.0, 0.125, false, true);
        assert!((moving.off[lift].length() - 0.582).abs() < 0.002);
        a.quiet = true;
        pose(&rig, &mut a, 1.0, 0.016, false, false);
        assert!(a.trick.is_none());
        a.quiet = false;
        pose(&rig, &mut a, 1.0, 0.016, false, false);
        a.dead = Some(0.0);
        pose(&rig, &mut a, 1.0, 0.016, false, false);
        assert!(a.trick.is_none());
    }

    #[test]
    fn bat_wings_move_continuously_from_any_beat_into_the_dive_and_back() {
        let m = Move::Strike;
        for hz in [25, 30, 60, 120] {
            let dt = 1.0 / hz as f32;
            let mut peak = 0.0_f32;
            for beat in 0..16 {
                let seed = beat as f32 / (16.0 * 3.4);
                let sample = |t: f32| {
                    let mut p = Pose::new();
                    let phase = t / m.duration();
                    let action = (0.0..=1.0).contains(&phase).then_some((m, phase));
                    rogue::flier_pose(&mut p, Style::Bat, t, seed, 0.0, action);
                    [J::WingL, J::WingR, J::WingTipL, J::WingTipR].map(|j| p.rot[j as usize])
                };
                for offset in [0.0, 0.25, 0.5, 0.75] {
                    let mut t = (offset - 1.0) * dt;
                    let mut last = sample(t);
                    while t < m.duration() {
                        t += dt;
                        let next = sample(t);
                        for (a, b) in last.into_iter().zip(next) {
                            peak = peak.max(a.angle_between(b));
                        }
                        last = next;
                    }
                }
            }
            eprintln!("Bat wings {hz} Hz peak {:.2} degrees", peak.to_degrees());
            assert!(peak / dt < 23.0, "{hz} Hz: {} rad/s", peak / dt);
        }
    }

    #[test]
    fn kestrel_and_flytrap_show_the_approach_before_contact() {
        for (model, joint, movement) in [
            (CreatureModel::Kestrel, J::LegL, Move::Strike),
            (CreatureModel::Flytrap, J::Jaw, Move::Bite(Accent::Teal)),
        ] {
            let (_, rig, _, _) = spawn_one(&Look::of(model, 42));
            let hit = movement.impact() * movement.duration();
            let sample = |seconds: f32| {
                let mut a = Anim::new(42, Vec3::ZERO);
                a.time = seconds;
                a.action = Some((movement, seconds / movement.duration()));
                pose(&rig, &mut a, 0.0, 0.0, false, false).rot[joint as usize]
            };
            let contact = sample(hit);
            let warning = sample(hit - 0.10);
            let span = warning.angle_between(contact);
            assert!(span > 1.4, "{model:?} lost its warning: {span}");
            let remaining = sample(hit - 0.05).angle_between(contact);
            assert!((0.45..1.15).contains(&remaining), "{model:?} {remaining}");
            for hz in [30, 60, 120] {
                let dt = 1.0 / hz as f32;
                for offset in [0.0, 0.25, 0.5, 0.75] {
                    let mut t = hit - (0.12 / dt).ceil() * dt + offset * dt;
                    let mut last = sample(t);
                    while t < hit {
                        t += dt;
                        let next = sample(t);
                        let speed = next.angle_between(last) / dt;
                        assert!(speed < 28.0, "{model:?} {hz} Hz: {speed} rad/s");
                        assert!(next.angle_between(contact) <= last.angle_between(contact) + 0.001);
                        last = next;
                    }
                }
            }
        }
    }

    #[test]
    fn slow_frames_keep_every_turn_of_the_leprechaun_spin() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Leprechaun, 7));
        let mut a = Anim::new(7, Vec3::ZERO);
        a.antic = Some(1);
        let mut last = Quat::IDENTITY;
        let mut arc = 0.0;
        for i in 0..=70 {
            // 10 Hz rendering, with the solver step limited to 50 ms.
            a.time = 1.0 + i as f32 / 10.0;
            let next = pose(&rig, &mut a, 1.0, 0.05, false, false).rot[J::Lift as usize];
            let forward = last.inverse() * next * Vec3::Z;
            let step = forward.x.atan2(forward.z);
            assert!(step >= -0.001, "spin reversed at frame {i}: {step}");
            arc += step;
            last = next;
        }
        assert!((arc - 8.0 * TAU).abs() < 0.05, "{arc}");
    }

    #[test]
    fn brief_travel_does_not_restart_an_interrupted_lap() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Quagga, 7));
        let mut a = Anim::new(7, Vec3::ZERO);
        a.antic = Some(2);
        let mut distance = 2.0;
        for i in 0..=24 {
            a.time = 2.75 + i as f32 / 60.0;
            let moving = (1..=6).contains(&i);
            let next = pose(&rig, &mut a, 1.0, 1.0 / 60.0, true, moving);
            let offset = (next.off[J::Lift as usize] * Vec3::new(1.0, 0.0, 1.0)).length();
            if i == 0 {
                assert!(offset > 1.1);
            } else {
                assert!(
                    offset <= distance + 0.001 && distance - offset < 0.16,
                    "frame {i}: {distance} -> {offset}"
                );
            }
            distance = offset;
        }
        assert!(distance < 0.01);
    }

    #[test]
    fn interrupted_laps_return_by_the_short_arc() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Quagga, 7));
        let lift = J::Lift as usize;
        for hz in [30, 60, 120] {
            let dt = 1.0 / hz as f32;
            for progress in [0.25, 0.75] {
                let mut a = Anim::new(7, Vec3::ZERO);
                a.antic = Some(2);
                a.time = 1.0 + progress * 7.0;
                let mut last = pose(&rig, &mut a, 1.0, dt, false, false);
                assert!(last.off[lift].length() > 1.1);
                let mut arc = 0.0;
                for _ in 0..hz / 3 {
                    a.time += dt;
                    let next = pose(&rig, &mut a, 0.0, dt, false, false);
                    let shift = next.off[lift].distance(last.off[lift]);
                    assert!(shift < 9.0 * dt, "{hz} Hz shift {shift}");
                    let angle = next.rot[lift].angle_between(last.rot[lift]);
                    assert!(angle < 15.0 * dt, "{hz} Hz angle {angle}");
                    arc += angle;
                    last = next;
                }
                assert!(arc < 2.1 && last.rot[lift].angle_between(Quat::IDENTITY) < 0.01);
                assert!(last.off[lift].length() < 0.01);
            }
        }
    }

    #[test]
    fn idle_ground_bird_pecks_without_dragging_its_toes() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Emu, 49));
        let at = |time| {
            let mut anim = Anim::new(49, Vec3::ZERO);
            anim.seed = 0.0;
            anim.time = time;
            pose(&rig, &mut anim, 0.0, 0.02, true, false)
        };
        let foot_frame = |pose: &Pose, [thigh, shin, foot]: [J; 3]| {
            let mut origin = Vec3::ZERO;
            let mut rotation = Quat::IDENTITY;
            for joint in [J::Lift, J::Body, thigh, shin, foot] {
                let j = joint as usize;
                origin += rotation * (rig.rest[j] + pose.off[j]);
                rotation *= pose.rot[j];
            }
            // Near the forward toe pad: tracks both a sliding ankle and a
            // foot pitching through the ground with the body.
            (
                origin + rotation * Vec3::new(0.0, -0.032, 0.17),
                rotation * Vec3::Y,
            )
        };
        let rest = at(2.55);
        let peak = at(3.30);
        assert!(
            peak.rot[J::Neck as usize].angle_between(rest.rot[J::Neck as usize]) > 1.0,
            "keep the visible neck reach"
        );
        for (thigh, shin, foot) in BIPED_LEGS {
            let limbs = [thigh, shin, foot];
            let (initial, _) = foot_frame(&rest, limbs);
            for frame in (140..=190).step_by(2) {
                let time = frame as f32 / 50.0;
                let (toe, sole_up) = foot_frame(&at(time), limbs);
                assert!(
                    toe.distance(initial) < 0.020,
                    "{foot:?} toe moves {:.3} m while pecking at {time:.2}s",
                    toe.distance(initial),
                );
                assert!(
                    sole_up.dot(Vec3::Y) > 0.998,
                    "{foot:?} tips off the floor while pecking at {time:.2}s"
                );
            }
        }
    }

    #[test]
    fn idle_hand_sweeps_outside_the_waist_and_settles_above_the_belt() {
        for build in 0..3 {
            let look = Look::with_choice(
                CreatureModel::Human,
                7,
                Some(Variant {
                    woman: true,
                    build,
                    ..default()
                }),
            );
            let (_, rig, _, _) = spawn_one(&look);
            let [arm, fore, hand] = [J::ArmL, J::ForeL, J::HandL].map(|j| j as usize);
            for frame in 0..=20 {
                let mut pose = Pose::new();
                // Full leftward weight shift and hand gesture at this phase.
                idle(
                    &mut pose,
                    &rig,
                    0.0,
                    1.0,
                    frame as f32 / 20.0,
                    &Anim::new(0, Vec3::ZERO),
                );
                biped_pose(
                    &mut pose,
                    &rig,
                    0.0,
                    0.0,
                    0.0,
                    None,
                    WalkingCarriage::Native,
                    HandAvailability::new(&rig, [false; 2]),
                );
                let elbow = rig.rest[arm] + pose.rot[arm] * rig.rest[fore];
                let lower = pose.rot[arm] * pose.rot[fore];
                let wrist = elbow + lower * rig.rest[hand];
                let tip = wrist + lower * pose.rot[hand] * (Vec3::NEG_Y * 0.09);
                for point in [wrist, tip] {
                    assert!(point.xz().length() > 0.15, "{build}/{frame}: {point:?}");
                }
                if frame == 20 {
                    assert!((0.05..0.14).contains(&wrist.y), "{wrist:?}");
                    assert!(tip.z > wrist.z && tip.y < wrist.y, "{tip:?}");
                }
            }
        }
    }

    #[test]
    fn yeti_idle_brings_each_fist_in_to_the_chest_in_turn() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Yeti, 17));
        let at = |time, weight| {
            let mut p = Pose::new();
            idle(&mut p, &rig, time, 0.0, weight, &Anim::new(0, Vec3::ZERO));
            p
        };
        let wrist = |p: &Pose, arm: J, fore: J, hand: J| {
            let [a, e, w] = [arm as usize, fore as usize, hand as usize];
            rig.rest[a] + p.rot[a] * (rig.rest[e] + p.rot[e] * rig.rest[w])
        };
        for (side, (arm, fore, hand, time)) in [
            (
                1.0,
                (J::ArmL, J::ForeL, J::HandL, (PI / 2.0 + 12.0 * TAU) / 12.0),
            ),
            (
                -1.0,
                (J::ArmR, J::ForeR, J::HandR, (-PI / 2.0 + 13.0 * TAU) / 12.0),
            ),
        ] {
            // The native fur chest sits around y=.28 and is .30 across the
            // midline to its outer edge. The wrist must be on its own side,
            // but come inward and back to the forward fur instead of the air.
            let point = wrist(&at(time, 1.0), arm, fore, hand);
            assert!(
                (0.12..0.32).contains(&(side * point.x))
                    && (0.18..0.50).contains(&point.y)
                    && (0.23..0.43).contains(&point.z),
                "chest beat misses on {hand:?}: {point:?}"
            );
            let other_beat = wrist(&at(time + PI / 12.0, 1.0), arm, fore, hand);
            assert!(
                other_beat.z > point.z + 0.055,
                "one fist must release while the other comes in"
            );
            let rest = wrist(&at(5.35, 1.0), arm, fore, hand);
            assert_eq!(rest, wrist(&Pose::new(), arm, fore, hand));
            assert_eq!(rest, wrist(&at(time, 0.0), arm, fore, hand));
        }
    }

    #[test]
    fn scout_idle_checks_its_grip_without_spinning_the_wrist() {
        let (_, mut rig, _, _) = spawn_one(&Look::of(CreatureModel::Scout, 104));
        let rest = Pose::new();
        let at = |time, weight| {
            let mut p = Pose::new();
            idle(&mut p, &rig, time, 0.0, weight, &Anim::new(0, Vec3::ZERO));
            p
        };
        let right = J::HandR as usize;
        for time in [2.95, 3.0, 4.2, 4.25, 5.5] {
            assert!(at(time, 1.0).rot[right].angle_between(rest.rot[right]) < 0.001);
        }
        let mut furthest: f32 = 0.0;
        for frame in 150..=210 {
            let time = frame as f32 / 50.0;
            let wrist = at(time, 1.0).rot[right];
            let twist = wrist.angle_between(rest.rot[right]);
            assert!(twist < 1.4, "idle wrist turns {twist:.2} rad at {time:.2}s");
            furthest = furthest.max(twist);
        }
        assert!(furthest > 0.45, "the grip check should still read");
        let active = at(3.60, 1.0);
        assert!(
            active.rot[J::ForeR as usize].angle_between(rest.rot[J::ForeR as usize]) > 0.42,
            "the forearm should bring the grip up instead of just turning the hand"
        );
        assert!(
            at(3.6, 0.4).rot[right].angle_between(rest.rot[right])
                < active.rot[right].angle_between(rest.rot[right]) * 0.5,
            "walking/action blend must also fade the grip check"
        );
        // Compare against the same idle body at the same time: this hand may
        // still be resting on a hip because of the shared idle stance.
        rig.style = Style::Common;
        let mut common = Pose::new();
        idle(&mut common, &rig, 3.6, 0.0, 1.0, &Anim::new(0, Vec3::ZERO));
        assert_eq!(active.rot[J::HandL as usize], common.rot[J::HandL as usize]);
    }

    #[test]
    fn strike_entry_admits_a_fresh_pose_and_releases_before_impact() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Human, 22));
        let mut anim = Anim::new(22, Vec3::ZERO);
        anim.yaw = 0.0;
        anim.time = 1.0;
        anim.speed = 0.16;
        for (phase, planted_index) in [(0.3, 0), (0.8, 1)] {
            anim.contacts = WalkContacts::default();
            anim.action = None;
            let cadence = biped_gait(rig.style).cadence;
            // Seed the contact at an earlier phase, then advance into the
            // swing. Setting the final phase before seeding leaves both
            // actual ankles at their anchors despite the synthetic clock.
            anim.walk = (phase - 0.18) * TAU / cadence;
            for _ in 0..8 {
                let _ = pose(&rig, &mut anim, 0.0, 0.02, true, true);
            }
            anim.walk = phase * TAU / cadence;
            let walk = pose(&rig, &mut anim, 0.0, 0.02, true, true);
            let seed = strike_entry_from_walk(&walk, &rig, &anim).expect("qualified walk");
            let swing = 1 - planted_index;
            assert!(
                seed.feet[swing]
                    .ankle
                    .distance(anim.contacts.feet[swing].unwrap().world)
                    / rig.scale
                    > 0.005,
                "the fixture must actually move the swinging ankle off its anchor"
            );
            assert!(seed.feet[planted_index].planted);
            assert!(!seed.feet[swing].planted);
            let legs = walk_legs(&rig, &anim);
            for (i, leg) in legs.iter().take(2).enumerate() {
                let leg = leg.unwrap();
                assert_eq!(
                    seed.feet[i].ankle,
                    posed_ankle(&walk, &rig, leg) * rig.scale
                );
            }
            anim.contacts.strike_entry = Some(seed);
            anim.act(Move::Strike);
            assert!(anim.contacts.rig.is_none());
            assert!(valid_strike_entry(&rig, &anim, 0.0));
            let transfer = anim.strike_entry.unwrap();
            anim.strike_entry = Some(StrikeEntryTransfer {
                seed: StrikeEntry {
                    rig: Entity::PLACEHOLDER,
                    ..seed
                },
                ..transfer
            });
            assert!(!valid_strike_entry(&rig, &anim, 0.0));
            anim.strike_entry = Some(transfer);
            anim.last.y += 0.1;
            assert!(!valid_strike_entry(&rig, &anim, 0.0));
            anim.last.y -= 0.1;
            anim.time = seed.time + 0.10;
            assert!(valid_strike_entry(
                &rig,
                &anim,
                0.10 / Move::Strike.duration()
            ));
            anim.time = seed.time + 0.25;
            assert!(!valid_strike_entry(&rig, &anim, 0.0));
            anim.time = seed.time;
            anim.action = Some((Move::Strike, 0.17 / Move::Strike.duration()));
            let _ = pose(&rig, &mut anim, 0.0, 0.0, false, false);
            assert!(anim.strike_entry.is_none());

            anim.action = None;
            anim.contacts.strike_entry = Some(seed);
            anim.time = seed.time + 0.10;
            anim.act(Move::Strike);
            assert!(
                anim.strike_entry.is_none(),
                "freshness is tested at the cue"
            );
        }
        anim.contacts.strike_entry = None;
        anim.action = None;
        anim.act(Move::Strike);
        assert!(
            anim.strike_entry.is_none(),
            "stationary action needs no carry"
        );
    }

    #[test]
    fn walking_emu_brings_solved_feet_into_its_first_peck() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Emu, 42));
        let strike = Move::Strike;
        for phase in [0.20, 0.70] {
            let mut anim = Anim::new(42, Vec3::ZERO);
            anim.yaw = 0.0;
            anim.time = 1.0;
            anim.speed = 0.32;
            anim.walk = phase * TAU / 1.6;
            for _ in 0..8 {
                let _ = pose(&rig, &mut anim, 0.0, 0.02, true, true);
            }
            let walk = pose(&rig, &mut anim, 0.0, 0.02, true, true);
            let [Some(left), Some(right), ..] = walk_legs(&rig, &anim) else {
                panic!("ground bird must have two walk contacts");
            };
            let feet = [left, right];
            let prior = feet.map(|leg| posed_ankle(&walk, &rig, leg));
            anim.contacts.strike_entry = strike_entry_from_walk(&walk, &rig, &anim);
            anim.act(strike);
            anim.time += 0.016;
            anim.action = Some((strike, 0.016 / strike.duration()));
            let entry = pose(&rig, &mut anim, 0.0, 0.016, false, false);
            for (i, leg) in feet.into_iter().enumerate() {
                let ankle = posed_ankle(&entry, &rig, leg);
                let shift = ankle.distance(prior[i]);
                assert!(
                    shift < 0.035,
                    "walk phase {phase} foot {i} jumped {shift:.3} m into the peck",
                );
            }

            anim.time += 0.19;
            anim.action = Some((strike, 0.206 / strike.duration()));
            let released = pose(&rig, &mut anim, 0.0, 0.0, false, false);
            assert!(anim.strike_entry.is_none(), "release before beak contact");
            let plain = pose(&rig, &mut anim, 0.0, 0.0, false, false);
            for leg in feet {
                assert_eq!(
                    posed_ankle(&released, &rig, leg),
                    posed_ankle(&plain, &rig, leg)
                );
            }
        }
    }

    #[test]
    fn moving_strike_entry_can_release_over_multiple_capped_steps() {
        let max_step = 0.05;
        assert!(max_step / Move::Strike.duration() > ACTION_SUPPORT_IN);
        assert!(STRIKE_ENTRY_RELEASE_SECS < Move::Strike.impact() * Move::Strike.duration());
        assert!(strike_entry_release(max_step, true) < strike_entry_release(max_step, false));
        for planted in [true, false] {
            assert_eq!(strike_entry_release(0.0, planted), 0.0);
            assert_eq!(
                strike_entry_release(STRIKE_ENTRY_RELEASE_SECS, planted),
                1.0
            );
            for step in [0.02, max_step] {
                let mut previous = 0.0;
                for frame in 1..=8 {
                    let next = strike_entry_release(step * frame as f32, planted);
                    assert!(next >= previous && next - previous < 0.65);
                    if frame == 1 {
                        assert!(0.0 < next && next < 0.5);
                    }
                    previous = next;
                }
                assert_eq!(previous, 1.0);
            }
        }
    }

    #[test]
    fn lead_foot_lands_before_the_knees_release_support() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Human, 7));
        let anim = Anim::new(7, Vec3::ZERO);
        let legs = walk_legs(&rig, &anim);
        let rest = biped_rest_contacts(&rig);
        for m in [
            Move::Heavy,
            Move::Thrust,
            Move::Bash,
            Move::Shove,
            Move::Hook,
            Move::Touch(Accent::Travel),
        ] {
            let sample = |t| {
                let mut p = Pose::new();
                biped_pose(
                    &mut p,
                    &rig,
                    0.0,
                    0.0,
                    0.0,
                    Some((m, t)),
                    WalkingCarriage::Native,
                    HandAvailability::new(&rig, [false; 2]),
                );
                grounded_action(&mut p, &rig, &anim, m, t);
                [0, 1].map(|i| posed_ankle(&p, &rig, legs[i].unwrap()))
            };
            let contact = sample(m.impact());
            let minimum = if m == Move::Hook { 0.13 } else { 0.15 };
            assert!(contact[0].z > rest[0].z + minimum);
            let start = if m == Move::Heavy { 0.70 } else { 0.60 };
            assert!(sample(start)[0].distance(contact[0]) < 0.001);
            let middle = sample((start + ACTION_SUPPORT_OUT) * 0.5);
            assert!((middle[0].z - (contact[0].z + rest[0].z) * 0.5).abs() < 0.001);
            assert!(middle[0].y > rest[0].y + 0.04);
            for step in 0..=32 {
                let t = start + (ACTION_SUPPORT_OUT - start) * step as f32 / 32.0;
                let feet = sample(t);
                assert!(feet[1].distance(rest[1]) < 0.001, "{m:?} rear at {t}");
                assert!(feet[0].y >= rest[0].y - 0.001, "{m:?} lead at {t}");
            }
            assert!(sample(ACTION_SUPPORT_OUT)[0].distance(rest[0]) < 0.001);
        }
    }

    #[test]
    fn hero_strike_stages_recovery_without_changing_impact() {
        assert_eq!(Move::Strike.duration(), 0.62);
        for step in 0..=1000 {
            let t = step as f32 / 1000.0;
            let (advance, lead_lift) = action_step(t, Move::Strike, true);
            let rear_lift = hero_strike_rear_phase(t).map_or(0.0, hero_strike_rear_lift);
            if t <= 0.715 {
                assert_eq!((advance, lead_lift), action_step(t, Move::Strike, false));
            }
            if rear_lift > 0.0 {
                assert_eq!((advance, lead_lift), (0.0, 0.0));
            }
        }
        let look = Look::with_choice(
            CreatureModel::Human,
            22,
            Some(Variant {
                woman: true,
                build: 0,
                figure: 2,
                ..Variant::default()
            }),
        );
        let (_, rig, _, _) = spawn_one(&look);
        let mut anim = Anim::new(22, Vec3::ZERO);
        anim.rest = 0.0;
        let legs = walk_legs(&rig, &anim);
        let legs = [legs[0].unwrap(), legs[1].unwrap()];
        let rest = biped_rest_contacts(&rig);
        let ankle = |anim: &mut Anim, t| {
            anim.action = Some((Move::Strike, t));
            let posed = pose(&rig, anim, 0.0, 0.0, false, false);
            legs.map(|leg| posed_ankle(&posed, &rig, leg))
        };
        let landed = ankle(&mut anim, 0.905);
        assert!(landed[0].distance(rest[0]) < 0.001, "{landed:?}");
        assert!(landed[1].distance(rest[1]) < 0.001, "{landed:?}");
        let pickup = ankle(&mut anim, 0.945);
        assert!((pickup[0].y - rest[0].y).abs() < 0.004, "{pickup:?}");
        assert!(pickup[1].y > rest[1].y + 0.008, "{pickup:?}");
        anim.action = Some((Move::Strike, 0.96));
        let posed = pose(&rig, &mut anim, 0.0, 0.0, false, false);
        let (rear_leg, rear_shin, rear_foot) = BIPED_LEGS[1];
        let sole_up = [J::Lift, J::Hips, rear_leg, rear_shin, rear_foot]
            .into_iter()
            .fold(Quat::IDENTITY, |chain, j| chain * posed.rot[j as usize])
            * Vec3::Y;
        assert!(sole_up.distance(Vec3::Y) < 1e-5, "{sole_up:?}");
        let end = ankle(&mut anim, 1.0);
        anim.action = None;
        let idle = pose(&rig, &mut anim, 0.0, 0.0, false, false);
        assert_eq!(end, legs.map(|leg| posed_ankle(&idle, &rig, leg)));
    }

    #[test]
    fn death_preroll_consumes_intended_heading_but_falling_bodies_keep_theirs() {
        for phase in [None, Some(-0.35), Some(0.0), Some(1.0)] {
            let (mut world, rig, _, meshes) = spawn_one(&Look::of(CreatureModel::Human, 7));
            let root = world
                .get::<ChildOf>(rig.joint(J::Lift).unwrap())
                .unwrap()
                .parent();
            let mut anim = Anim::new(7, Vec3::ZERO);
            anim.yaw = 0.0;
            anim.dead = phase;
            // Scene death supplies a corridor-aware heading during the negative
            // pre-roll; a nonnegative death must discard stale walking targets.
            anim.target_yaw = Some(FRAC_PI_2);
            world.entity_mut(root).insert((rig, anim));
            world.insert_resource(meshes);
            let mut time = Time::<()>::default();
            time.advance_by(std::time::Duration::from_secs_f32(0.05));
            world.insert_resource(time);
            let mut animation = Schedule::default();
            animation.add_systems(animate);
            animation.run(&mut world);
            let anim = world.get::<Anim>(root).unwrap();
            if phase.is_none_or(|d| d < 0.0) {
                let expected = FRAC_PI_2 * (1.0 - (-0.05f32 * 12.0).exp());
                assert!(
                    (anim.yaw - expected).abs() < 1e-6,
                    "pre-roll/living heading was discarded: {phase:?}, yaw={}",
                    anim.yaw
                );
                assert_eq!(anim.target_yaw, Some(FRAC_PI_2));
            } else {
                assert_eq!(anim.yaw, 0.0);
                assert_eq!(anim.target_yaw, None);
            }
            if phase == Some(-0.35) {
                for _ in 0..8 {
                    animation.run(&mut world);
                }
                let anim = world.get::<Anim>(root).unwrap();
                assert!(anim.dead.unwrap() > 0.0);
                assert_eq!(anim.target_yaw, None);
                assert!(
                    (anim.yaw - FRAC_PI_2).abs() < 0.02,
                    "body must face the selected corridor before the fall"
                );
                let heading = anim.yaw;
                for _ in 0..25 {
                    animation.run(&mut world);
                }
                assert_eq!(
                    world.get::<Anim>(root).unwrap().yaw,
                    heading,
                    "falling body must not keep turning"
                );
            }
        }
    }

    #[test]
    fn living_to_dead_transition_stops_idle_layers_with_retained_rest() {
        for (model, wardrobe) in [
            (CreatureModel::Human, Wardrobe::Commoner),
            (CreatureModel::Human, Wardrobe::Knight),
            (CreatureModel::Human, Wardrobe::SylvanDuelist),
            (CreatureModel::Mage, Wardrobe::Native),
        ] {
            for woman in [false, true] {
                let look = Look::with_choice(model, 7, Some(Variant { woman, ..default() }))
                    .dressed(wardrobe);
                let (_, rig, _, _) = spawn_one(&look);
                for death in [0.0, 0.5, 1.0] {
                    for gag in 0..=macarena::ID {
                        // Explicitly select an active antic and establish that it
                        // actually moves this living fixture before testing death.
                        let mut lively = Anim::new(7, Vec3::ZERO);
                        lively.time = 4.0;
                        lively.antic = Some(gag);
                        let dancing = pose(&rig, &mut lively, 1.0, 0.0, false, false);
                        // A zero-time refresh preserves an interrupted gesture.
                        // Compare with an independent non-performing actor.
                        let mut baseline = Anim::new(7, Vec3::ZERO);
                        baseline.time = lively.time;
                        let resting = pose(&rig, &mut baseline, 0.0, 0.0, false, false);
                        assert!(
                            dancing.rot != resting.rot || dancing.off != resting.off,
                            "inactive antic fixture: {model:?}/{wardrobe:?}, gag={gag}"
                        );
                        let mut ordinary = Anim::new(7, Vec3::ZERO);
                        ordinary.dead = Some(death);
                        let mut quiet = Anim::new(7, Vec3::ZERO);
                        quiet.dead = Some(death);
                        ordinary.antic = Some(gag);
                        quiet.antic = Some(gag);
                        quiet.quiet = true;
                        let mut first = None;
                        // Explicit refresh can publish the first pose without a
                        // time step. Continue through an active antic interval.
                        for frame in 0..4 {
                            let time = 4.0 + frame as f32 / 60.0;
                            let dt = if frame == 0 { 0.0 } else { 1.0 / 60.0 };
                            ordinary.time = time;
                            quiet.time = time;
                            let actual = pose(&rig, &mut ordinary, 1.0, dt, false, false);
                            let expected = pose(&rig, &mut quiet, 1.0, dt, false, false);
                            assert_eq!(actual.rot, expected.rot,
                            "living fidget leaked into transitioning {model:?}/{wardrobe:?}, woman={woman}, time={time}");
                            assert_eq!(actual.off, expected.off);
                            let snapshot = (actual.rot, actual.off);
                            if let Some(first) = first {
                                assert_eq!(snapshot, first, "fixed death phase must not idle");
                            } else {
                                first = Some(snapshot);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn discovered_corpses_start_without_living_fidgets_across_humanoid_outfits() {
        for (model, wardrobe) in [
            (CreatureModel::Human, Wardrobe::Commoner),
            (CreatureModel::Human, Wardrobe::Knight),
            (CreatureModel::Human, Wardrobe::SylvanDuelist),
            (CreatureModel::Mage, Wardrobe::Native),
        ] {
            for woman in [false, true] {
                let look = Look::with_choice(model, 7, Some(Variant { woman, ..default() }))
                    .dressed(wardrobe);
                let (_, rig, _, _) = spawn_one(&look);
                for gag in 0..3 {
                    // Explicitly select an active antic and establish that it
                    // actually moves this living fixture before testing death.
                    let mut lively = Anim::new(7, Vec3::ZERO);
                    lively.time = 4.0;
                    lively.antic = Some(gag);
                    let dancing = pose(&rig, &mut lively, 1.0, 0.0, false, false);
                    // A zero-time refresh preserves an interrupted gesture.
                    // Compare with an independent non-performing actor.
                    let mut baseline = Anim::new(7, Vec3::ZERO);
                    baseline.time = lively.time;
                    let resting = pose(&rig, &mut baseline, 0.0, 0.0, false, false);
                    assert!(
                        dancing.rot != resting.rot || dancing.off != resting.off,
                        "inactive antic fixture: {model:?}/{wardrobe:?}, gag={gag}"
                    );
                    let mut ordinary = Anim::corpse(7);
                    let mut quiet = Anim::corpse(7);
                    ordinary.antic = Some(gag);
                    quiet.antic = Some(gag);
                    quiet.quiet = true;
                    let mut first = None;
                    // Explicit refresh can publish the first pose without a
                    // time step. Continue through an active antic interval.
                    for frame in 0..4 {
                        let time = 4.0 + frame as f32 / 60.0;
                        let dt = if frame == 0 { 0.0 } else { 1.0 / 60.0 };
                        ordinary.time = time;
                        quiet.time = time;
                        let actual = pose(&rig, &mut ordinary, 1.0, dt, false, false);
                        let expected = pose(&rig, &mut quiet, 1.0, dt, false, false);
                        assert_eq!(actual.rot, expected.rot,
                            "living fidget leaked into discovered {model:?}/{wardrobe:?}, woman={woman}, time={time}");
                        assert_eq!(actual.off, expected.off);
                        let snapshot = (actual.rot, actual.off);
                        if let Some(first) = first {
                            assert_eq!(snapshot, first, "settled skeleton must not animate");
                        } else {
                            first = Some(snapshot);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn discovered_corpse_revival_recovers_living_idle_blend() {
        let (mut world, rig, _, meshes) = spawn_one(&Look::of(CreatureModel::Human, 7));
        let root = world
            .get::<ChildOf>(rig.joint(J::Lift).unwrap())
            .unwrap()
            .parent();
        let entities: Vec<_> = rig.joints.iter().flatten().copied().collect();
        assert!(!entities.is_empty());
        world.entity_mut(root).insert((rig, Anim::corpse(7)));
        world.insert_resource(meshes);
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
        world.insert_resource(time);
        let mut animation = Schedule::default();
        animation.add_systems(animate);
        animation.run(&mut world);
        let corpse = world.get::<Anim>(root).unwrap();
        assert_eq!(corpse.fallen, 1.0, "ordinary update retains settled fall");
        assert_eq!(
            corpse.rest, 0.0,
            "discovered corpse starts without living idle"
        );
        world.get_mut::<Anim>(root).unwrap().dead = None;
        let mut previous: Vec<_> = entities
            .iter()
            .map(|&entity| *world.get::<Transform>(entity).unwrap())
            .collect();
        let mut prior_rest = 0.0;
        for _ in 0..60 {
            animation.run(&mut world);
            let anim = world.get::<Anim>(root).unwrap();
            assert!(
                anim.rest > prior_rest,
                "revival gradually restores idle blend"
            );
            prior_rest = anim.rest;
            for (index, &entity) in entities.iter().enumerate() {
                let current = *world.get::<Transform>(entity).unwrap();
                assert!(current.rotation.is_finite() && current.translation.is_finite());
                assert!(
                    current.rotation.angle_between(previous[index].rotation) < 0.2,
                    "revival must not snap a skeletal joint"
                );
                assert!(
                    current.translation.distance(previous[index].translation) < 0.1,
                    "revival must not jump a skeletal joint"
                );
                previous[index] = current;
            }
        }
        let revived = world.get::<Anim>(root).unwrap();
        assert_eq!(revived.fallen, 0.0);
        assert!(revived.rest > 0.99);
        assert_eq!(
            Anim::new(7, Vec3::ZERO).rest,
            1.0,
            "ordinary live construction still starts fully at rest"
        );
    }

    #[test]
    fn moving_jump_keeps_live_contacts_across_action_and_pose_refresh() {
        let look = Look::with_choice(CreatureModel::Human, 7, None);
        let (mut world, rig, _, meshes) = spawn_one(&look);
        let root = world
            .get::<ChildOf>(rig.joint(J::Lift).unwrap())
            .unwrap()
            .parent();
        let mut anim = Anim::new(7, Vec3::ZERO);
        anim.speed = 0.74;
        anim.walk = 1.2;
        grounded_world_walk(&mut Pose::new(), &rig, &mut anim, 0.15, true);
        let owner = rig.joint(J::Lift);
        assert_eq!(anim.contacts.rig, owner);
        anim.act(Move::Jump);
        assert_eq!(anim.contacts.rig, owner, "jump must inherit the stride");
        world.entity_mut(root).insert((rig, anim, PoseRefresh));
        world.insert_resource(meshes);
        let mut refresh = Schedule::default();
        refresh.add_systems(refresh_pose);
        refresh.run(&mut world);
        let contacts = &world.get::<Anim>(root).unwrap().contacts;
        assert_eq!(contacts.rig, owner);
        assert!(contacts.settle.is_none(), "refresh cannot start braking");
    }

    #[test]
    fn explicit_pose_refresh_preserves_time_and_held_frames() {
        let look = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                ..default()
            }),
        )
        .dressed(Wardrobe::Leotard);
        let (mut world, rig, _, meshes) = spawn_one(&look);
        let root = world
            .get::<ChildOf>(rig.joint(J::Lift).unwrap())
            .unwrap()
            .parent();
        let hand = rig.joint(J::HandR).unwrap();
        let original_hand = *world.get::<Transform>(hand).unwrap();
        let mut anim = Anim::new(7, Vec3::ZERO);
        anim.time = 3.0;
        anim.walk = 0.7;
        anim.speed = 0.2;
        anim.hurt = Some(0.1);
        anim.action = Some((Move::Jump, 0.4));
        world.entity_mut(root).insert((rig, anim, PoseRefresh));
        world.insert_resource(meshes);
        let mut refresh = Schedule::default();
        refresh.add_systems(refresh_pose);
        refresh.run(&mut world);
        assert!(
            world.get::<PoseRefresh>(root).is_none(),
            "requests are consumed once"
        );
        let anim = world.get::<Anim>(root).unwrap();
        assert_eq!(
            (anim.time, anim.walk, anim.speed, anim.hurt),
            (3.0, 0.7, 0.2, Some(0.1))
        );
        assert!(matches!(anim.action, Some((Move::Jump, 0.4))));
        assert_ne!(
            *world.get::<Transform>(hand).unwrap(),
            original_hand,
            "refresh must actually pose geometry"
        );
        let snapshot = |world: &mut World| {
            let transforms: Vec<_> = world
                .query::<(Entity, &Transform)>()
                .iter(world)
                .map(|(e, t)| (e, *t))
                .collect();
            let geometry: Vec<_> = world
                .resource::<Assets<Mesh>>()
                .iter()
                .map(|(id, mesh)| {
                    let positions = match mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() {
                        bevy::mesh::VertexAttributeValues::Float32x3(p) => p.clone(),
                        _ => panic!("expected positions"),
                    };
                    (id, positions)
                })
                .collect();
            (transforms, geometry)
        };
        let held = snapshot(&mut world);
        for _ in 0..5 {
            refresh.run(&mut world);
        }
        assert_eq!(
            snapshot(&mut world),
            held,
            "unrequested refresh cannot alter joints or cloth/hair meshes"
        );
    }

    #[test]
    fn repeated_explicit_pose_refresh_preserves_joints_without_dirtying_them() {
        // Costume names are cosmetic recipes, never mechanical classes.
        for (model, wardrobe) in [
            (CreatureModel::Human, Wardrobe::Leotard),
            (CreatureModel::Human, Wardrobe::Commoner),
            (CreatureModel::Human, Wardrobe::Knight),
            (CreatureModel::Human, Wardrobe::RoyalPrincess),
            (CreatureModel::Human, Wardrobe::SylvanDuelist),
            (CreatureModel::Mage, Wardrobe::Native),
            (CreatureModel::Emu, Wardrobe::Native),
            (CreatureModel::Quagga, Wardrobe::Native),
            (CreatureModel::Centaur, Wardrobe::Native),
        ] {
            let look = Look::with_choice(
                model,
                7,
                Some(Variant {
                    woman: true,
                    ..default()
                }),
            )
            .dressed(wardrobe);
            let (mut world, rig, _, meshes) = spawn_one(&look);
            let root = world
                .get::<ChildOf>(rig.joint(J::Lift).unwrap())
                .unwrap()
                .parent();
            let entities: Vec<_> = rig.joints.iter().flatten().copied().collect();
            assert!(
                !entities.is_empty(),
                "real articulated rig, not an empty query"
            );
            let mut anim = Anim::new(7, Vec3::ZERO);
            anim.time = 3.0;
            anim.action = Some((Move::Jump, 0.4));
            world.entity_mut(root).insert((rig, anim, PoseRefresh));
            world.insert_resource(meshes);
            let mut refresh = Schedule::default();
            refresh.add_systems(refresh_pose);
            refresh.run(&mut world);
            let before: Vec<_> = entities
                .iter()
                .map(|&e| *world.get::<Transform>(e).unwrap())
                .collect();
            world.increment_change_tick();
            world.clear_trackers();
            world.entity_mut(root).insert(PoseRefresh);
            refresh.run(&mut world);
            let after: Vec<_> = entities
                .iter()
                .map(|&e| *world.get::<Transform>(e).unwrap())
                .collect();
            assert_eq!(
                before, after,
                "same timestamp must preserve every joint value"
            );
            let changed = entities
                .iter()
                .filter(|&&e| world.entity(e).get_ref::<Transform>().unwrap().is_changed())
                .count();
            assert_eq!(
                changed,
                0,
                "identical explicit pose dirtied {changed}/{} joints",
                entities.len()
            );
            eprintln!(
                "{model:?}/{wardrobe:?}: {} joint publications, {changed} changed",
                entities.len()
            );
            assert_eq!(world.get::<Anim>(root).unwrap().time, 3.0);
            world.get_mut::<Anim>(root).unwrap().action = Some((Move::Jump, 0.6));
            world.entity_mut(root).insert(PoseRefresh);
            refresh.run(&mut world);
            if model == CreatureModel::Human {
                assert!(
                    entities
                        .iter()
                        .zip(before)
                        .any(|(&e, t)| *world.get::<Transform>(e).unwrap() != t),
                    "a different requested phase must still publish its changed pose"
                );
            }
        }
    }

    #[test]
    fn jump_returns_to_the_authored_stance_without_a_knee_snap() {
        for woman in [false, true] {
            let (_, rig, _, _) = spawn_one(&Look::with_choice(
                CreatureModel::Human,
                7,
                Some(Variant { woman, ..default() }),
            ));
            let anim = Anim::new(7, Vec3::ZERO);
            let legs = walk_legs(&rig, &anim);
            assert_eq!(legs.iter().flatten().count(), 2);
            let sample = |phase: Option<f32>| {
                let mut p = Pose::new();
                biped_pose(
                    &mut p,
                    &rig,
                    0.0,
                    0.0,
                    0.0,
                    phase.map(|t| (Move::Jump, t)),
                    WalkingCarriage::Native,
                    HandAvailability::new(&rig, [false; 2]),
                );
                if let Some(t) = phase {
                    grounded_action(&mut p, &rig, &anim, Move::Jump, t);
                }
                p
            };
            let rest = sample(None);
            for t in [0., 0.0001, 0.9999, 1.] {
                let p = sample(Some(t));
                for leg in legs.into_iter().flatten() {
                    for joint in [leg.thigh, leg.shin, leg.foot] {
                        let angle = p.rot[joint as usize].angle_between(rest.rot[joint as usize]);
                        assert!(
                            angle < 0.003,
                            "woman={woman} t={t} joint={joint:?} angle={angle}"
                        );
                    }
                    let displacement =
                        posed_ankle(&p, &rig, leg).distance(posed_ankle(&rest, &rig, leg));
                    assert!(displacement < 0.0001, "ankle moved {displacement} at {t}");
                }
            }
            let scale = rig.humanoid.unwrap().build;
            for tick in 0..=200 {
                let t = tick as f32 / 200.0;
                let p = sample(Some(t));
                for leg in legs.into_iter().flatten() {
                    let height = posed_ankle(&p, &rig, leg).y - leg.rest.y;
                    if t <= JUMP_TAKEOFF || t >= JUMP_LANDING {
                        assert!(
                            height.abs() < 0.004 * scale,
                            "woman={woman} t={t} ankle height={height}"
                        );
                    } else if tick == 100 {
                        assert!((height - 0.39 * scale).abs() < 0.001);
                        assert!((p.off[J::Lift as usize].y - 0.30 * scale).abs() < 0.001);
                    }
                }
            }
        }
    }

    #[test]
    fn four_foot_jump_uses_actual_ground_support_and_airborne_tuck() {
        let mut failures = Vec::new();
        for model in [
            CreatureModel::Hellhound,
            CreatureModel::DragonWhelp,
            CreatureModel::Griffin,
            CreatureModel::Equine,
            CreatureModel::Quagga,
            CreatureModel::Unicorn,
            CreatureModel::Centaur,
            CreatureModel::Aquator,
            CreatureModel::Xeroc,
        ] {
            let (_, rig, _, _) = spawn_one(&Look::with_choice(model, 42, None));
            let sample = |phase: Option<f32>| {
                let mut anim = Anim::new(42, Vec3::ZERO);
                anim.quiet = true;
                anim.action = phase.map(|t| (Move::Jump, t));
                pose(&rig, &mut anim, 0.0, 0.0, false, false)
            };
            let anim = Anim::new(42, Vec3::ZERO);
            let legs = walk_legs(&rig, &anim);
            assert_eq!(
                legs.iter().flatten().count(),
                4,
                "{model:?} four support limbs"
            );
            let rest = sample(None);
            let heights = |p: &Pose| {
                legs.map(|leg| {
                    let leg = leg.unwrap();
                    posed_ankle(p, &rig, leg).y - posed_ankle(&rest, &rig, leg).y
                })
            };
            let lift = J::Lift as usize;
            let crouch = sample(Some(0.15));
            let flight = sample(Some(0.5));
            let peak = heights(&flight);
            let sink = crouch.off[lift].y - rest.off[lift].y;
            let rise = flight.off[lift].y - rest.off[lift].y;
            eprintln!(
                "{model:?} legs={} sink={sink:.3} rise={rise:.3} ankles={peak:?}",
                rig.legs
            );
            if sink > -0.05 * rig.legs
                || rise < 0.20 * rig.legs
                || peak.iter().any(|h| *h < 0.22 * rig.legs)
            {
                failures.push(format!(
                    "{model:?}: sink {sink:.3}, rise {rise:.3}, ankles {peak:?}"
                ));
            }
            for t in [
                0.0, 0.0001, 0.08, 0.15, 0.25, 0.3, 0.7, 0.85, 0.95, 0.9999, 1.0,
            ] {
                let p = sample(Some(t));
                if heights(&p)
                    .iter()
                    .any(|h| h.abs() > 0.025 * rig.legs + 0.01)
                {
                    failures.push(format!(
                        "{model:?}: planted at {t} height {:?}",
                        heights(&p)
                    ));
                }
                if [0., 1.].contains(&t) {
                    for leg in legs.into_iter().flatten() {
                        for j in [leg.thigh, leg.shin, leg.foot] {
                            assert!(
                                p.rot[j as usize].angle_between(rest.rot[j as usize]) < 0.002,
                                "{model:?}/{j:?}: jump boundary {t} changed the rest pose"
                            );
                        }
                    }
                }
            }
            // Sample the whole cue, not just its key poses. The first and
            // last frames can be exact while a mid-action branch still snaps.
            let mut previous = sample(None);
            let mut peak_speed = 0.0_f32;
            for tick in 1..=200 {
                let t = tick as f32 / 200.0;
                let p = sample(Some(t));
                for leg in legs.into_iter().flatten() {
                    for j in [leg.thigh, leg.shin, leg.foot] {
                        let speed = p.rot[j as usize].angle_between(previous.rot[j as usize])
                            * 200.0
                            / Move::Jump.duration();
                        peak_speed = peak_speed.max(speed);
                    }
                    let displacement =
                        posed_ankle(&p, &rig, leg).distance(posed_ankle(&previous, &rig, leg));
                    assert!(
                        displacement * 200.0 / Move::Jump.duration() < 6.0 * rig.legs + 0.2,
                        "{model:?}/{:?}: ankle motion snaps at {t}, speed {}",
                        leg.foot,
                        displacement * 200.0 / Move::Jump.duration()
                    );
                }
                previous = p;
            }
            eprintln!("{model:?}: peak joint speed {peak_speed:.2} rad/s");
            assert!(peak_speed < 30.0, "{model:?}: jump joint snaps");
            for boundary in [0.0_f32, JUMP_TAKEOFF, JUMP_LANDING, 1.0] {
                let low = (boundary - 0.0001).max(0.0);
                let high = (boundary + 0.0001).min(1.0);
                let a = sample(Some(low));
                let b = sample(Some(high));
                for leg in legs.into_iter().flatten() {
                    if posed_ankle(&a, &rig, leg).distance(posed_ankle(&b, &rig, leg)) > 0.003 {
                        failures.push(format!("{model:?}: ankle snaps at {boundary}"));
                    }
                    for j in [leg.thigh, leg.shin, leg.foot] {
                        if a.rot[j as usize].angle_between(b.rot[j as usize]) > 0.025 {
                            failures.push(format!("{model:?}/{j:?}: joint snaps at {boundary}"));
                        }
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn four_foot_jump_preserves_walk_entry_and_landing_ownership() {
        let (_, grasping, _, _) =
            spawn_one(&Look::with_choice(CreatureModel::Jabberwock, 42, None));
        assert!(!four_foot_support(&grasping));
        for model in [
            CreatureModel::Hellhound,
            CreatureModel::Centaur,
            CreatureModel::Unicorn,
        ] {
            let (_, rig, _, _) = spawn_one(&Look::with_choice(model, 42, None));
            let mut anim = Anim::new(42, Vec3::ZERO);
            anim.speed = 0.6;
            anim.walk = 1.2;
            grounded_world_walk(&mut Pose::new(), &rig, &mut anim, 0.15, true);
            let owner = rig.joint(J::Lift);
            assert_eq!(anim.contacts.rig, owner);
            anim.act(Move::Jump);
            assert_eq!(anim.contacts.rig, owner);
            for (t, supported) in [
                (0.0, true),
                (0.04, true),
                (0.08, false),
                (0.3, false),
                (0.5, false),
                (0.7, true),
                (0.9, true),
            ] {
                anim.action = Some((Move::Jump, t));
                assert_eq!(uses_walk_support(&rig, &anim), supported, "{model:?} {t}");
            }
            // At the two boundaries the airborne cue must not replace the
            // ordinary local gait or its equipment carriage.
            let sample = |phase: Option<f32>| {
                let mut anim = Anim::new(42, Vec3::ZERO);
                anim.quiet = true;
                anim.speed = 0.6;
                anim.walk = 1.2;
                anim.action = phase.map(|t| (Move::Jump, t));
                pose(&rig, &mut anim, 0.0, 0.0, false, true)
            };
            let gait = sample(None);
            for t in [0.0, 1.0] {
                let boundary = sample(Some(t));
                for j in 0..JOINTS {
                    assert!(
                        boundary.rot[j].abs_diff_eq(gait.rot[j], 1e-5),
                        "{model:?} joint {j}, t={t}"
                    );
                    assert!(
                        boundary.off[j].abs_diff_eq(gait.off[j], 1e-5),
                        "{model:?} offset {j}, t={t}"
                    );
                }
            }
        }
    }

    #[test]
    fn jump_crouch_has_bounded_speed_at_phase_boundaries() {
        for boundary in [0.0_f32, JUMP_TAKEOFF, JUMP_LANDING, 1.0] {
            let start = (boundary - 0.0001).max(0.0);
            let end = (boundary + 0.0001).min(1.0);
            let speed = (jump_profile(end).0 - jump_profile(start).0).abs()
                / ((end - start) * Move::Jump.duration());
            assert!(speed < 12.0, "crouch speed={speed} at phase {boundary}");
        }
        assert!(jump_profile(0.15).0 > 0.9, "retain takeoff crouch");
        assert!(jump_profile(0.85).0 > 0.8, "retain landing absorption");
        assert_eq!(jump_profile(0.5).0, 0.0);
    }

    #[test]
    fn phantom_sweep_loops_and_releases_the_arms_for_actions() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Phantom, 18));
        let pose_at = |cycle: f32, action| {
            let mut pose = Pose::new();
            biped_pose(
                &mut pose,
                &rig,
                1.,
                cycle / biped_gait(rig.style).cadence,
                0.,
                action,
                WalkingCarriage::Native,
                HandAvailability::new(&rig, [false; 2]),
            );
            pose.rot
        };
        let action = Some((Move::Strike, Move::Strike.impact()));
        for joint in [J::ArmL, J::ArmR, J::ForeL, J::ForeR] {
            let j = joint as usize;
            let start = pose_at(0., None)[j];
            assert!(start.angle_between(pose_at(PI, None)[j]) > 0.18);
            assert!(start.angle_between(pose_at(TAU - 0.01, None)[j]) < 0.01);
            assert_eq!(pose_at(PI, action)[j], pose_at(0., action)[j]);
        }
    }

    #[test]
    fn zombie_reach_follows_the_drag_and_yields_to_the_attack() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Zombie, 18));
        let pose_at = |cycle: f32, speed, action| {
            let mut pose = Pose::new();
            biped_pose(
                &mut pose,
                &rig,
                speed,
                cycle / biped_gait(rig.style).cadence,
                0.,
                action,
                WalkingCarriage::Native,
                HandAvailability::new(&rig, [false; 2]),
            );
            pose.rot
        };
        let reach = pose_at(PI, 1., None);
        let trail = pose_at(0., 1., None);
        for joint in [J::ArmL, J::ArmR, J::ForeL, J::HandL] {
            let j = joint as usize;
            assert!(reach[j].angle_between(trail[j]) > 0.16);
            assert!(pose_at(TAU - 0.01, 1., None)[j].angle_between(trail[j]) < 0.01);
            let action = Some((Move::Strike, Move::Strike.impact()));
            assert_eq!(pose_at(PI, 1., action)[j], pose_at(0., 0., action)[j]);
        }
    }

    #[test]
    fn biped_attacks_reach_contact_without_snapping_through_rest() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Human, 7));
        let sample = |m, t| {
            let mut p = Pose::new();
            biped_pose(
                &mut p,
                &rig,
                0.0,
                0.0,
                0.0,
                Some((m, t)),
                WalkingCarriage::Native,
                HandAvailability::new(&rig, [false; 2]),
            );
            p
        };
        for arm in [J::ArmL, J::ArmR] {
            let raised = sample(Move::Heavy, 0.35).rot[arm as usize] * Vec3::NEG_Y;
            assert!(raised.y > 0.65 && raised.z > 0.4, "{raised:?}");
        }
        for m in [
            Move::Heavy,
            Move::Thrust,
            Move::Combo(false),
            Move::Combo(true),
            Move::Bash,
            Move::Shove,
            Move::Cast(Accent::Ember),
            Move::Touch(Accent::Travel),
            Move::Touch(Accent::Amber),
            Move::Fear,
            Move::Hook,
        ] {
            let contact = sample(m, m.impact());
            let held = sample(m, m.impact() + 0.05);
            assert!(contact.off[J::Lift as usize].z > 0.1);
            for j in [
                J::ArmL,
                J::ArmR,
                J::ForeL,
                J::ForeR,
                J::HandL,
                J::HandR,
                J::Torso,
            ] {
                assert!(
                    contact.rot[j as usize].angle_between(held.rot[j as usize]) < 0.002,
                    "{m:?}"
                );
            }
            for hz in [30.0, 60.0, 120.0] {
                let dt = 1.0 / (hz * m.duration());
                // Half-frame offsets catch peaks between samples.
                for i in 0..(2.0 / dt).ceil() as usize {
                    let t = i as f32 * dt * 0.5;
                    let a = sample(m, t);
                    let b = sample(m, (t + dt).min(1.0));
                    for (joint, (from, to)) in a.rot.iter().zip(b.rot).enumerate() {
                        let speed = from.angle_between(to) * hz;
                        assert!(
                            speed < 32.0,
                            "{m:?} joint {joint} at {t} and {hz} Hz: {speed} rad/s"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn quick_gestures_keep_the_hand_in_motion_through_the_cue() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Human, 7));
        let a = Anim::new(7, Vec3::ZERO);
        let sample = |m, t| {
            let mut p = Pose::new();
            biped_pose(
                &mut p,
                &rig,
                0.,
                0.,
                0.,
                Some((m, t)),
                WalkingCarriage::Native,
                HandAvailability::new(&rig, [false; 2]),
            );
            grounded_action(&mut p, &rig, &a, m, t);
            let mut hand = Vec3::ZERO;
            for joint in [J::HandR, J::ForeR, J::ArmR, J::Torso, J::Hips, J::Lift] {
                let i = joint as usize;
                hand = rig.rest[i] + p.off[i] + p.rot[i] * hand;
            }
            (hand, p)
        };
        let touch = Move::Touch(Accent::Travel);
        let mut fastest = 0.0_f32;
        for m in [touch, Move::Hook, Move::Fear] {
            for hz in [30., 60., 120.] {
                let dt = 1. / (hz * m.duration());
                let mut angle = 0.0_f32;
                let mut step = 0.0_f32;
                for i in 0..(4. / dt).ceil() as usize {
                    let t = i as f32 * dt * 0.25;
                    let (from, p) = sample(m, t);
                    let (to, q) = sample(m, (t + dt).min(1.));
                    step = step.max(from.distance(to));
                    for j in [J::ArmR, J::ForeR, J::Torso] {
                        angle = angle.max(p.rot[j as usize].angle_between(q.rot[j as usize]));
                    }
                }
                eprintln!(
                    "{m:?} {hz} Hz: wrist {step:.3}, angle {:.1}",
                    angle.to_degrees()
                );
                fastest = fastest.max(step * hz);
            }
        }
        let ready = sample(touch, 0.23).0;
        let contact = sample(touch, touch.impact()).0;
        assert!(contact.z > ready.z + 0.4);
        for i in 0..=32 {
            let t = 0.23 + (touch.impact() - 0.23) * i as f32 / 32.;
            let wrist = sample(touch, t).0;
            assert!(
                wrist.y > ready.y.min(contact.y) - 0.04,
                "dropped at {t}: {wrist:?}"
            );
        }
        assert!(fastest < 15., "{fastest} units/s");
    }

    #[test]
    fn strike_keeps_its_reach_without_a_one_frame_snap() {
        let look = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: false,
                ..default()
            }),
        );
        let (_, rig, _, _) = spawn_one(&look);
        let sample = |t| {
            let mut p = Pose::new();
            biped_pose(
                &mut p,
                &rig,
                0.0,
                0.0,
                0.0,
                Some((Move::Strike, t)),
                WalkingCarriage::Native,
                HandAvailability::new(&rig, [false; 2]),
            );
            p
        };
        let arm = |t| sample(t).rot[J::ArmR as usize];
        let base = arm(0.0);
        assert!(arm(1.0).angle_between(base) < 0.001);
        assert!(arm(0.5).angle_between(base * fwd(1.25)) < 0.001);
        assert!(arm(Move::Strike.impact()).angle_between(base * fwd(0.32)) < 0.1);
        let duration = Move::Strike.duration();
        for hz in [20., 30., 50., 60., 120., 240.] {
            let dt = 1.0 / hz / duration;
            let mut t = 0.0;
            while t + dt <= 1.0 {
                let a = sample(t);
                let b = sample(t + dt);
                for joint in [J::ArmR, J::ForeR, J::HandR, J::Torso] {
                    let angle = a.rot[joint as usize].angle_between(b.rot[joint as usize]);
                    assert!(
                        angle * hz < 40.,
                        "{hz} Hz phase {t}: {joint:?} moved {angle} rad"
                    );
                }
                let lift = J::Lift as usize;
                assert!(a.off[lift].distance(b.off[lift]) * hz < 4.0);
                t += dt;
            }
        }
        // Match the rearward pose in the cloth contact fixture at tick 93.
        let phase = 8.0 / (50.0 * duration);
        let draw = ease(phase / 0.38);
        let rear = base * fwd(-2.1 * draw) * Quat::from_rotation_z(-0.3 * draw);
        assert!(arm(phase).angle_between(rear) < 0.001);
        assert!(arm(0.29).angle_between(base) > 1.7);
    }

    #[test]
    fn moving_actions_preserve_the_gait_at_both_boundaries() {
        let (_, rig, _, _) = spawn_one(&Look::with_choice(CreatureModel::Human, 7, None));
        for action in [
            Move::Jump,
            Move::Gesture,
            Move::Focus,
            Move::Strike,
            Move::Thrust,
            Move::Heavy,
        ] {
            for phase in [0.0, 1.2, 3.5, 5.0] {
                let sample = |action| {
                    let mut p = Pose::new();
                    biped_pose(
                        &mut p,
                        &rig,
                        0.74,
                        phase,
                        0.0,
                        action,
                        WalkingCarriage::Poised,
                        HandAvailability::new(&rig, [false; 2]),
                    );
                    p
                };
                let walk = sample(None);
                for t in [0.0, 1.0] {
                    let boundary = sample(Some((action, t)));
                    for joint in [
                        J::Hips,
                        J::Torso,
                        J::ArmL,
                        J::ArmR,
                        J::ForeL,
                        J::ForeR,
                        J::HandL,
                        J::HandR,
                        J::Head,
                    ] {
                        let i = joint as usize;
                        assert!(
                            walk.rot[i].abs_diff_eq(boundary.rot[i], 1e-5),
                            "{action:?} {joint:?} at {t}"
                        );
                    }
                    assert!(walk.off[J::Lift as usize]
                        .abs_diff_eq(boundary.off[J::Lift as usize], 1e-5));
                }
            }
        }
    }

    #[test]
    fn jump_arms_move_continuously_through_takeoff_and_landing() {
        let look = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: false,
                ..default()
            }),
        );
        let (_, rig, _, _) = spawn_one(&look);
        let arms = |t| {
            let mut p = Pose::new();
            biped_pose(
                &mut p,
                &rig,
                0.0,
                0.0,
                0.0,
                Some((Move::Jump, t)),
                WalkingCarriage::Native,
                HandAvailability::new(&rig, [false; 2]),
            );
            [J::ArmL, J::ArmR, J::ForeL, J::ForeR].map(|j| p.rot[j as usize])
        };
        // Limit angular travel per real second at supported review rates,
        // including samples straddling the flight boundaries at finer steps.
        for hz in [20.0, 50.0, 60.0, 120.0, 240.0] {
            let dt = 1.0 / hz / Move::Jump.duration();
            let mut t = 0.0;
            while t < 1.0 {
                let end = (t + dt).min(1.0);
                for (a, b) in arms(t).into_iter().zip(arms(end)) {
                    let speed = a.angle_between(b) / ((end - t) * Move::Jump.duration());
                    assert!(speed < 14.0, "{hz}Hz t={t}: arm speed={speed}");
                }
                t = end;
            }
        }
        for boundary in [JUMP_TAKEOFF, JUMP_LANDING] {
            for (a, b) in arms(boundary - 0.0001)
                .into_iter()
                .zip(arms(boundary + 0.0001))
            {
                assert!(
                    a.angle_between(b) < 0.004,
                    "arm snaps at flight boundary {boundary}"
                );
            }
        }
        // Smoothing must preserve the recognizable overhead flight pose.
        assert!(arms(0.5)[0].angle_between(arms(0.0)[0]) > 2.0);
    }

    #[test]
    fn medusa_gaze_keeps_its_knees_under_the_skirt_with_both_feet_down() {
        for build in 0..=2 {
            let (_, rig, _, _) = spawn_one(&Look::with_choice(
                CreatureModel::Medusa,
                42,
                Some(Variant {
                    woman: true,
                    build,
                    ..default()
                }),
            ));
            let a = Anim::new(42, Vec3::ZERO);
            let legs = walk_legs(&rig, &a);
            let sample = |action: Option<(Move, f32)>| {
                let mut p = Pose::new();
                biped_pose(
                    &mut p,
                    &rig,
                    0.0,
                    0.0,
                    0.0,
                    action,
                    WalkingCarriage::Native,
                    HandAvailability::new(&rig, [false; 2]),
                );
                if let Some((m, t)) = action {
                    grounded_action(&mut p, &rig, &a, m, t);
                }
                p
            };
            let knee_z = |p: &Pose, leg: WalkLeg| {
                let chain =
                    p.rot[J::Lift as usize] * p.rot[J::Hips as usize] * p.rot[leg.thigh as usize];
                let at = walk_hip(p, &rig, leg)
                    + chain * (rig.rest[leg.shin as usize] + p.off[leg.shin as usize]);
                // Cloth hangs from the hips, so compare in this worn frame.
                let hips = p.off[J::Lift as usize]
                    + p.rot[J::Lift as usize]
                        * (rig.rest[J::Hips as usize] + p.off[J::Hips as usize]);
                let frame = p.rot[J::Lift as usize] * p.rot[J::Hips as usize];
                (frame.inverse() * (at - hips)).z
            };
            let rest = sample(None);
            for phase in [0.28, Move::Gaze.impact(), 0.68] {
                let gaze = sample(Some((Move::Gaze, phase)));
                assert!(
                    gaze.rot[J::ArmL as usize].angle_between(rest.rot[J::ArmL as usize]) > 0.20
                );
                for leg in legs.into_iter().flatten() {
                    let push = knee_z(&gaze, leg) - knee_z(&rest, leg);
                    assert!(
                        push < 0.052,
                        "build {build}, phase {phase:.2}, {:?} advanced {push:.3} into the skirt",
                        leg.foot
                    );
                    let foot_slide =
                        posed_ankle(&gaze, &rig, leg).distance(posed_ankle(&rest, &rig, leg));
                    assert!(
                        foot_slide < 0.024,
                        "build {build}, {:?} moved {foot_slide:.3} during the planted gaze",
                        leg.foot
                    );
                }
            }
        }
    }

    #[test]
    fn robed_focus_keeps_the_knees_near_rest_with_both_feet_planted() {
        let at = |p: &Pose, rig: &Rig, leg: J, shin: J, foot: J| {
            let l = J::Lift as usize;
            let h = J::Hips as usize;
            let [leg, shin, foot] = [leg, shin, foot].map(|j| j as usize);
            let hips = p.off[l] + p.rot[l] * (rig.rest[h] + p.off[h]);
            let torso = p.rot[l] * p.rot[h];
            let knee = hips
                + torso
                    * (rig.rest[leg] + p.off[leg] + p.rot[leg] * (rig.rest[shin] + p.off[shin]));
            let ankle = knee + torso * p.rot[leg] * p.rot[shin] * (rig.rest[foot] + p.off[foot]);
            (knee, ankle)
        };
        let anim = Anim::new(22, Vec3::ZERO);
        for model in [CreatureModel::Mage, CreatureModel::RedMage] {
            for woman in [false, true] {
                let look = Look::with_choice(
                    model,
                    22,
                    Some(Variant {
                        woman,
                        build: 2,
                        ..default()
                    }),
                );
                let (_, rig, _, _) = spawn_one(&look);
                assert!(rig.robe.is_some());
                let mut idle = Pose::new();
                biped_pose(
                    &mut idle,
                    &rig,
                    0.0,
                    0.0,
                    0.0,
                    None,
                    WalkingCarriage::Native,
                    HandAvailability::new(&rig, [false; 2]),
                );
                for phase in [0.27, 0.5, 0.78] {
                    let mut p = Pose::new();
                    biped_pose(
                        &mut p,
                        &rig,
                        0.0,
                        0.0,
                        0.0,
                        Some((Move::Focus, phase)),
                        WalkingCarriage::Native,
                        HandAvailability::new(&rig, [false; 2]),
                    );
                    grounded_action(&mut p, &rig, &anim, Move::Focus, phase);
                    for ((leg, shin, foot), target) in
                        BIPED_LEGS.into_iter().zip(biped_rest_contacts(&rig))
                    {
                        let (knee, ankle) = at(&p, &rig, leg, shin, foot);
                        let (rest_knee, _) = at(&idle, &rig, leg, shin, foot);
                        assert!(
                            ankle.distance(target) < 0.014,
                            "{model:?} foot drift {ankle:?} vs {target:?}"
                        );
                        assert!(
                            knee.z - rest_knee.z < 0.14,
                            "{model:?} focus drives knee {:.3}m forward",
                            knee.z - rest_knee.z
                        );
                    }
                    assert!(
                        p.rot[J::ArmR as usize].angle_between(idle.rot[J::ArmR as usize]) > 1.0
                    );
                }
                let (_, unrobed, _, _) = spawn_one(&look.dressed(Wardrobe::Knight));
                assert!(unrobed.robe.is_none());
                let mut p = Pose::new();
                biped_pose(
                    &mut p,
                    &unrobed,
                    0.0,
                    0.0,
                    0.0,
                    Some((Move::Focus, 0.5)),
                    WalkingCarriage::Native,
                    HandAvailability::new(&unrobed, [false; 2]),
                );
                assert_eq!(p.off[J::Lift as usize].y, -0.08);
            }
        }
    }

    #[test]
    fn mage_replacement_support_has_no_invisible_floor_length_robe() {
        for model in [CreatureModel::Mage, CreatureModel::RedMage] {
            for woman in [false, true] {
                let look = Look::with_choice(model, 17, Some(Variant { woman, ..default() }))
                    .dressed(Wardrobe::Knight);
                let (_, mut rig, _, _) = spawn_one(&look);
                assert!(rig.robe.is_none());
                let contacts = biped_rest_contacts(&rig);
                let mut caster = Pose::new();
                caster.rot[J::Hips as usize] = fwd(0.65);
                caster.off[J::Lift as usize] = Vec3::new(0.0, -0.2, 0.3);
                let mut ordinary = Pose::new();
                ordinary.rot = caster.rot;
                ordinary.off = caster.off;
                fit_biped_support(&mut caster, &rig, &contacts, 1.0);
                rig.style = Style::Common;
                fit_biped_support(&mut ordinary, &rig, &contacts, 1.0);
                assert_eq!(
                    caster.off, ordinary.off,
                    "support follows worn cloth, not caster identity"
                );
            }
        }
    }

    #[test]
    fn explicit_antic_is_local_to_its_actor_without_global_boredom() {
        use crate::creatures::rogue_tests::animate_look;
        let look = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let (mut app, root) = animate_look(look, 1, |_| Vec3::ZERO);
        let forearm = app
            .world()
            .get::<Rig>(root)
            .unwrap()
            .joint(J::ForeL)
            .unwrap();
        let sample = |app: &mut App, antic| {
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.antic = antic;
            anim.time = 1.0 + 0.5 * 7.0 - 0.016;
            app.update();
            app.world().get::<Transform>(forearm).unwrap().rotation
        };
        let ordinary = sample(&mut app, None);
        let forced = sample(&mut app, Some(2));
        assert!(
            forced.angle_between(ordinary) > 0.5,
            "explicit studio antic never started"
        );
        assert!(app.world().get_resource::<Boredom>().is_none());
        // An authored scene reset discards the outgoing antic frame, just
        // like a teleport replacing the animation clock.
        app.world_mut().get_mut::<Anim>(root).unwrap().trick = None;
        let restored = sample(&mut app, None);
        assert!(
            restored.angle_between(ordinary) < 0.15,
            "ordinary idle was altered"
        );
    }

    #[test]
    fn gesture_leg_support_tracks_ownership_not_antic_presence() {
        let wraith = Look::with_choice(
            CreatureModel::Wraith,
            42,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let (_, shroud, _, _) = spawn_one(&wraith);
        let (_, dancer, _, _) = spawn_one(
            &Look::with_choice(
                CreatureModel::Human,
                42,
                Some(Variant {
                    woman: true,
                    ..default()
                }),
            )
            .dressed(Wardrobe::SylvanDuelist),
        );
        for rig in [&shroud, &dancer] {
            assert!(!rig.hip_garments.is_empty());
        }
        assert!(macarena::eligible(&dancer, &Anim::new(42, Vec3::ZERO)));
        let sample = |rig: &Rig, gag, fun, time| {
            let mut a = Anim::new(42, Vec3::ZERO);
            a.antic = gag;
            a.time = time;
            a.rest = 1.0;
            pose(rig, &mut a, fun, 0.0, false, false)
        };
        assert!(sample(&shroud, Some(0), 1., 4.5).posed_leg_support);
        assert!(!sample(&shroud, Some(1), 1., 4.5).posed_leg_support);
        assert!(!sample(&shroud, Some(0), 1., 8.5).posed_leg_support);
        assert!(!sample(&shroud, None, 0., 4.5).posed_leg_support);
        assert!(sample(&dancer, Some(2), 1., 4.5).posed_leg_support);
        assert!(sample(&dancer, Some(macarena::ID), 1., 4.5).posed_leg_support);

        let mut p = Pose::new();
        p.posed_leg_support = true;
        p.with_gesture_leg_support(&shroud, |p| p.r(J::ArmL, fwd(0.2)));
        assert!(
            p.posed_leg_support,
            "a gesture cannot erase another contact solve"
        );
    }

    #[test]
    fn flirt_preserves_occupied_grips_and_other_gesture_beats() {
        let base = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let (_, bare, _, _) = spawn_one(&base);
        let (_, shielded, _, _) = spawn_one(&base.clone().equipped(Equipment {
            shield: Some(tor_protocol::livery::Livery::ROYAL),
            ..default()
        }));
        let (_, closed, _, _) = spawn_one(&base.with_grip_occupancy([false, true]));
        let initial = || {
            let mut p = Pose::new();
            for (arm, fore, hand) in [(J::ArmR, J::ForeR, J::HandR), (J::ArmL, J::ForeL, J::HandL)]
            {
                p.r(arm, fwd(0.12));
                p.r(fore, fwd(0.25));
                p.r(hand, bow(0.05));
            }
            p
        };
        let arm = |p: &Pose, side| {
            let joints = if side == GripSide::Left {
                [J::ArmL, J::ForeL, J::HandL]
            } else {
                [J::ArmR, J::ForeR, J::HandR]
            };
            joints.map(|j| (p.rot[j as usize], p.off[j as usize]))
        };
        let sample = |rig: &Rig, props, phase: f32| {
            let mut a = Anim::new(7, Vec3::ZERO);
            a.antic = Some(2);
            a.held_props = props;
            a.time = 1.0 + 7.0 * phase;
            let mut p = initial();
            antic_frame::apply(&mut p, rig, &mut a, 1.0, 1.0, false, 0.016);
            p
        };
        for phase in [0.2, 0.5, 0.65] {
            let free = sample(&bare, [false, false], phase);
            let rest = initial();
            for side in GripSide::ALL {
                assert_ne!(
                    arm(&free, side),
                    arm(&rest, side),
                    "{phase}: free gesture should move {side:?}"
                );
            }
            for (label, rig, props, unavailable) in [
                ("right weapon", &bare, [true, false], [true, false]),
                ("left weapon", &bare, [false, true], [false, true]),
                ("both weapons", &bare, [true, true], [true, true]),
                ("closed mesh", &closed, [false, false], [false, true]),
                ("shield", &shielded, [false, false], [false, true]),
            ] {
                let guarded = sample(rig, props, phase);
                for side in GripSide::ALL {
                    let expected = if unavailable[side.index()] {
                        &rest
                    } else {
                        &free
                    };
                    assert_eq!(
                        arm(&guarded, side),
                        arm(expected, side),
                        "{label} {side:?} at {phase}"
                    );
                }
                for j in [J::Lift, J::Hips, J::Torso, J::LegL, J::ShinL] {
                    assert_eq!(
                        guarded.rot[j as usize], free.rot[j as usize],
                        "{label}: body gesture"
                    );
                    assert_eq!(
                        guarded.off[j as usize], free.off[j as usize],
                        "{label}: body gesture"
                    );
                }
            }
        }
    }

    #[test]
    fn women_of_every_kind_flirt_and_men_do_not() {
        // The flirt's kiss: her left forearm bent to her lips.
        let kissing = |model: CreatureModel, woman: bool| {
            let look = Look::with_choice(model, 7, Some(Variant { woman, ..default() }));
            let (mut app, root) =
                crate::creatures::rogue_tests::animate_look(look, 1, |_| Vec3::ZERO);
            let world = app.world_mut();
            let mut anim = world.get_mut::<Anim>(root).unwrap();
            anim.antic = Some(2);
            // A second of frames, ending at the height of the kiss, lets
            // her idle and the antic ease fully in.
            anim.time = 1.0 + 0.5 * 7.0 - 60.0 * 0.016;
            world.insert_resource(Boredom(BORED_AFTER + 10.0));
            for _ in 0..60 {
                app.update();
            }
            let rig = app.world().get::<Rig>(root).unwrap();
            let fore = rig.joint(J::ForeL).unwrap();
            let bend = app.world().get::<Transform>(fore).unwrap().rotation;
            // The kiss pose, with the arm's resting elbow bend laid over it.
            bend.angle_between(fwd(2.2) * fwd(0.25)) < 0.08
        };
        for model in [
            CreatureModel::Human,
            CreatureModel::Orc,
            CreatureModel::Nymph,
        ] {
            assert!(kissing(model, true), "{model:?}: she blows a kiss");
            assert!(!kissing(model, false), "{model:?}: he does not");
        }
    }

    #[test]
    fn hobgoblin_idle_leaves_held_items_at_rest() {
        assert_hobgoblin_fidget_keeps_right_grip(|p, rig| {
            idle(p, rig, 3.75, 0.0, 1.0, &Anim::new(0, Vec3::ZERO));
        });
    }

    #[test]
    fn guardian_robot_holds_its_stops_and_keeps_the_feet_planted() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Guardian, 7));
        let sample = |time| {
            let mut p = Pose::new();
            antics(
                &mut p,
                &rig,
                &mut AnticFrame::new(time, 0, (time - 1.0) / 7.0, 1.0),
            );
            p
        };
        let locked = sample(3.0);
        assert_eq!(
            locked.rot[J::Head as usize],
            sample(3.1).rot[J::Head as usize]
        );
        assert!((locked.rot[J::Head as usize] * Vec3::Z).x < -0.7);
        assert!((sample(2.0).rot[J::Torso as usize] * Vec3::Z).x > 0.3);
        for hz in [30, 60, 120] {
            let mut previous = sample(1.0);
            for i in 1..=7 * hz {
                let p = sample(1.0 + i as f32 / hz as f32);
                for joint in [J::Lift, J::Hips, J::LegL, J::LegR, J::FootL, J::FootR] {
                    assert_eq!(p.rot[joint as usize], Quat::IDENTITY);
                }
                for joint in [J::Head, J::Torso, J::ArmL, J::ForeL, J::ArmR, J::ForeR] {
                    let j = joint as usize;
                    let speed = p.rot[j].angle_between(previous.rot[j]) * hz as f32;
                    assert!(speed < 10.0, "{joint:?} at {hz} Hz: {speed} rad/s");
                }
                previous = p;
            }
        }
    }

    #[test]
    fn hobgoblin_lookout_antic_leaves_held_items_at_rest() {
        for (progress, side) in [(0.3, 1.0), (0.65, -1.0)] {
            assert_hobgoblin_fidget_keeps_right_grip(|p, rig| {
                antics(
                    p,
                    rig,
                    &mut AnticFrame::new(1.0 + 7.0 * progress, 1, progress, 1.0),
                );
                let forward = p.rot[J::Head as usize] * Vec3::Z;
                assert!(forward.x * side > 0.50, "the lookout checks each side");
            });
        }
    }

    fn assert_hobgoblin_fidget_keeps_right_grip(fidget: impl Fn(&mut Pose, &Rig)) {
        let base = Look::with_choice(
            CreatureModel::Hobgoblin,
            17,
            Some(Variant {
                woman: false,
                ..default()
            }),
        );
        let mut helmet = Equipment::default();
        helmet.select("helm").unwrap();
        for look in [base.clone(), base.equipped(helmet)] {
            let (_, rig, _, _) = spawn_one(&look);
            let mut p = Pose::new();
            fidget(&mut p, &rig);
            // A prop is a child of the real right-hand joint. Head and
            // neck can react without swinging that shared attachment.
            for j in [J::Torso, J::ArmR, J::ForeR, J::HandR] {
                assert!(
                    p.rot[j as usize].angle_between(Quat::IDENTITY) < 0.001
                        && p.off[j as usize] == Vec3::ZERO,
                    "a Hobgoblin fidget moved the held-item chain at joint {}",
                    j as usize
                );
            }
            assert!(
                p.rot[J::Head as usize].angle_between(Quat::IDENTITY) > 0.12,
                "the Hobgoblin still has a legible head gesture"
            );
        }
    }

    #[test]
    fn explicit_antics_keep_ownership_over_fitted_idle_contacts() {
        for (model, time) in [(CreatureModel::Orc, 5.0), (CreatureModel::Troll, 6.25)] {
            let (_, rig, _, _) = spawn_one(&Look::with_choice(
                model,
                42,
                Some(Variant {
                    woman: false,
                    ..default()
                }),
            ));
            let mut a = Anim::new(42, Vec3::ZERO);
            a.seed = 0.0;
            a.time = time;
            a.antic = Some(0);
            let p = pose(&rig, &mut a, 1.0, 0.016, false, false);
            let local = |j: J| {
                Affine3A::from_rotation_translation(
                    p.rot[j as usize],
                    rig.rest[j as usize] + p.off[j as usize],
                )
            };
            let [right, left] = [[J::ArmR, J::ForeR, J::HandR], [J::ArmL, J::ForeL, J::HandL]].map(
                |[arm, fore, hand]| {
                    Vec3::from((local(arm) * local(fore) * local(hand)).translation)
                },
            );
            if model == CreatureModel::Orc {
                assert!(
                    left.distance(right) > 0.24,
                    "knuckle contact overrides the flex antic"
                );
            } else {
                assert!(
                    left.y < rig.rest[J::Head as usize].y,
                    "scalp scratch overrides the belly-drum antic"
                );
            }
        }
    }

    #[test]
    fn mend_uses_free_hands_and_keeps_occupied_props_outward() {
        use crate::creatures::rogue_tests::{animate_look, attach_test_props};

        for (model, woman, build) in [
            (CreatureModel::Human, false, 1),
            (CreatureModel::Human, true, 2),
            (CreatureModel::Mage, true, 0),
        ] {
            for (occupied, shield) in [
                ([false, false], false),
                ([true, false], false),
                ([false, true], false),
                ([true, true], false),
                ([false, false], true),
                ([true, false], true),
            ] {
                let mut equipment = Equipment::default();
                if model == CreatureModel::Human {
                    equipment.select("leather").unwrap();
                }
                if shield {
                    equipment.shield = Some(tor_protocol::livery::Livery::ROYAL);
                }
                let look = Look::with_choice(
                    model,
                    42,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                )
                .equipped(equipment)
                .with_grip_occupancy(occupied);
                let (mut app, root) = animate_look(look, 12, |_| Vec3::ZERO);
                let mut materials = Assets::<StandardMaterial>::default();
                let mut library =
                    PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
                attach_test_props(&mut app, root, &mut library, occupied);
                let mut sample = |phase: Option<f32>| {
                    let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                    anim.quiet = true;
                    anim.yaw = 0.0;
                    anim.action = phase.map(|t| (Move::Mend, t - 0.016 / Move::Mend.duration()));
                    app.update();
                    let world = app.world();
                    let rig = world.get::<Rig>(root).unwrap();
                    assert_eq!(world.get::<Anim>(root).unwrap().held_props, occupied);
                    let local = |j| *world.get::<Transform>(rig.joint(j).unwrap()).unwrap();
                    GripSide::ALL.map(|side| {
                        let [arm, fore, hand] = side.arm_chain().map(local);
                        let wrist = arm.translation
                            + arm.rotation * (fore.translation + fore.rotation * hand.translation);
                        let shaft = arm.rotation * fore.rotation * hand.rotation * Vec3::Z;
                        (wrist, shaft)
                    })
                };
                let rest = sample(None);
                for phase in [0.32, 0.56, 0.77] {
                    let action = sample(Some(phase));
                    for side in GripSide::ALL {
                        let i = side.index();
                        let sign = if side == GripSide::Left { 1.0 } else { -1.0 };
                        let (wrist, shaft) = action[i];
                        if occupied[i] {
                            assert!(
                                wrist.x * sign > 0.10 && shaft.x * sign > 0.12 && shaft.y > 0.08,
                                "{model:?}/{occupied:?}/shield={shield}/{phase}/{side:?}: occupied grip aims into body or floor: {wrist:?}, {shaft:?}"
                            );
                        } else if !(shield && side == GripSide::Left) {
                            assert!(
                                wrist.z - rest[i].0.z > 0.06,
                                "{model:?}/{occupied:?}/shield={shield}/{phase}/{side:?}: no free hand tending gesture"
                            );
                        }
                    }
                }
                let recovered = sample(Some(0.995));
                for i in 0..2 {
                    assert!(recovered[i].0.distance(rest[i].0) < 0.05);
                }
            }
        }
    }

    #[test]
    fn orc_knuckle_crack_brings_emitted_hands_together() {
        use crate::creatures::rogue_tests::points_under;
        for (woman, build, geared) in [
            (false, 0, false),
            (false, 1, false),
            (false, 2, false),
            (true, 0, false),
            (true, 1, false),
            (true, 2, false),
            (false, 2, true),
            (true, 1, true),
        ] {
            let mut look = Look::with_choice(
                CreatureModel::Orc,
                42,
                Some(Variant {
                    woman,
                    build,
                    ..default()
                }),
            );
            if geared {
                let mut equipment = Equipment::default();
                equipment.select("plate-mail").unwrap();
                equipment.select("riding-gloves").unwrap();
                look = look.equipped(equipment);
            }
            let (world, rig, _, meshes) = spawn_one(&look);
            let scale = rig.humanoid.unwrap().build;
            let sample = |time: f32| {
                let mut a = Anim::new(42, Vec3::ZERO);
                a.seed = 0.0;
                a.time = time;
                let p = pose(&rig, &mut a, 0.0, 0.016, false, false);
                let local = |j: J| {
                    Affine3A::from_rotation_translation(
                        p.rot[j as usize],
                        rig.rest[j as usize] + p.off[j as usize],
                    )
                };
                [
                    ([J::ArmR, J::ForeR, J::HandR], GripSide::Right),
                    ([J::ArmL, J::ForeL, J::HandL], GripSide::Left),
                ]
                .map(|([arm, fore, hand], side)| {
                    let grip = rig.joint(hand).unwrap();
                    let at = local(arm) * local(fore) * local(hand);
                    let mesh_scale = world.get::<Transform>(grip).unwrap().scale;
                    let mut inner = if side == GripSide::Right {
                        f32::NEG_INFINITY
                    } else {
                        f32::INFINITY
                    };
                    for q in points_under(&world, &meshes, grip) {
                        let x = at.transform_point3(q * mesh_scale).x;
                        inner = if side == GripSide::Right {
                            inner.max(x)
                        } else {
                            inner.min(x)
                        };
                    }
                    (Vec3::from(at.translation), inner)
                })
            };
            let [right, left] = sample(5.0);
            let gap = left.1 - right.1;
            assert!(
                (-0.015 * scale..0.045 * scale).contains(&gap),
                "Orc woman={woman} build={build} geared={geared}: emitted hand gap {gap:.3}"
            );
            assert!((right.0.y - left.0.y).abs() < 0.05 * scale);
            assert!((right.0.z - left.0.z).abs() < 0.05 * scale);
            for time in [3.8, 6.2] {
                let [right, left] = sample(time);
                assert!(left.1 - right.1 > 0.16 * scale, "the hands must release");
            }
        }
    }

    #[test]
    fn orc_knuckle_crack_yields_to_either_attached_prop() {
        use crate::creatures::rogue_tests::animate_look;

        // Match the male review scene; a woman's independent free-left hip
        // gesture is allowed to continue when only her primary grip is busy.
        let look = Look::with_choice(
            CreatureModel::Orc,
            42,
            Some(Variant {
                woman: false,
                build: 1,
                ..default()
            }),
        );
        let (mut app, root) = animate_look(look, 1, |_| Vec3::ZERO);
        let sample = |app: &mut App, quiet: bool| {
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.seed = 0.0;
            anim.time = 5.0 - 0.016;
            anim.quiet = quiet;
            app.update();
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            [J::ArmR, J::ForeR, J::HandR, J::ArmL, J::ForeL, J::HandL].map(|j| {
                world
                    .get::<Transform>(rig.joint(j).unwrap())
                    .unwrap()
                    .rotation
            })
        };
        let empty = sample(&mut app, false);
        let quiet = sample(&mut app, true);
        assert!(
            empty[0].angle_between(quiet[0]) > 0.4,
            "the free-hand fidget must be active"
        );

        let mut materials = Assets::<StandardMaterial>::default();
        let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
        for occupied in [[true, false], [false, true], [true, true]] {
            let attached = crate::creatures::rogue_tests::attach_test_props(
                &mut app,
                root,
                &mut library,
                occupied,
            );
            let armed = sample(&mut app, false);
            assert_eq!(app.world().get::<Anim>(root).unwrap().held_props, occupied);
            let quiet = sample(&mut app, true);
            // The full renderer retains small stance and contact motion.
            // Isolate the authored gesture exactly in the pose-level test.
            for (i, (actual, reference)) in armed.into_iter().zip(quiet).enumerate() {
                let angle = actual.angle_between(reference);
                assert!(
                    angle < 0.15,
                    "{occupied:?}: joint {i} carries a prop through a knuckle crack ({angle:.3} rad)"
                );
            }
            for prop in attached {
                app.world_mut().despawn(prop);
            }
        }
        let restored = sample(&mut app, false);
        let quiet = sample(&mut app, true);
        assert_eq!(
            app.world().get::<Anim>(root).unwrap().held_props,
            [false; 2]
        );
        assert!(
            restored[0].angle_between(quiet[0]) > 0.4,
            "removing props restores the fidget"
        );
    }

    #[test]
    fn idle_two_grip_gestures_yield_to_either_busy_hand() {
        for (model, time) in [(CreatureModel::Orc, 5.0), (CreatureModel::Yeti, 6.5)] {
            let look = Look::with_choice(
                model,
                42,
                Some(Variant {
                    woman: false,
                    ..default()
                }),
            );
            let (_, rig, _, _) = spawn_one(&look);
            let sample = |props| {
                let mut a = Anim::new(42, Vec3::ZERO);
                a.held_props = props;
                let mut p = Pose::new();
                if !rogue::idle(&mut p, &rig, time, &a, 1.0) {
                    idle(&mut p, &rig, time, 0.0, 1.0, &a);
                }
                rogue::contact_fidget(&mut p, &rig, &a, time, 1.0);
                p
            };
            let empty = sample([false, false]);
            for arm in [J::ArmR, J::ArmL] {
                assert!(
                    empty.rot[arm as usize].angle_between(Quat::IDENTITY) > 0.08,
                    "{model:?}: empty grip must participate"
                );
            }
            for props in [[true, false], [false, true], [true, true]] {
                let blocked = sample(props);
                for j in [J::ArmR, J::ForeR, J::HandR, J::ArmL, J::ForeL, J::HandL] {
                    assert_eq!(
                        blocked.rot[j as usize],
                        Quat::IDENTITY,
                        "{model:?} {props:?} {j:?}"
                    );
                }
                // Breathing and stance should not be removed with the fidget.
                assert_eq!(blocked.rot[J::Torso as usize], empty.rot[J::Torso as usize]);
            }
        }
    }

    #[test]
    fn idle_hand_gestures_respect_their_required_side() {
        for (model, side, time) in [
            (CreatureModel::Leprechaun, GripSide::Right, 3.8),
            (CreatureModel::Nymph, GripSide::Left, 5.5),
            (CreatureModel::Medusa, GripSide::Left, 5.0),
            (CreatureModel::Wraith, GripSide::Left, 6.5),
            (CreatureModel::Vampire, GripSide::Left, 6.5),
            (CreatureModel::Mage, GripSide::Left, 4.9),
        ] {
            let look = Look::with_choice(
                model,
                42,
                Some(Variant {
                    woman: false,
                    ..default()
                }),
            );
            let (_, rig, _, _) = spawn_one(&look);
            let arm = if side == GripSide::Left {
                J::ArmL
            } else {
                J::ArmR
            };
            let sample = |props| {
                let mut a = Anim::new(42, Vec3::ZERO);
                a.held_props = props;
                let mut p = Pose::new();
                if !rogue::idle(&mut p, &rig, time, &a, 1.0) {
                    idle(&mut p, &rig, time, 0.0, 1.0, &a);
                }
                rogue::contact_fidget(&mut p, &rig, &a, time, 1.0);
                p
            };
            let free = sample([false, false]);
            assert!(
                free.rot[arm as usize].angle_between(Quat::IDENTITY) > 0.2,
                "{model:?} free fidget"
            );
            let mut other_busy = [false; 2];
            other_busy[1 - side.index()] = true;
            assert_eq!(
                sample(other_busy).rot,
                free.rot,
                "{model:?} opposite grip is irrelevant"
            );
            let mut busy = [false; 2];
            busy[side.index()] = true;
            let blocked = sample(busy);
            assert!(
                blocked.rot[arm as usize].angle_between(Quat::IDENTITY) < 0.01,
                "{model:?} occupied gesture"
            );
            assert_eq!(blocked.off[J::Lift as usize], free.off[J::Lift as usize]);
        }
    }

    #[test]
    fn nymph_welcome_uses_the_composed_open_palm_and_preserves_the_other_chain() {
        for build in 0..3 {
            let look = Look::preview_adjusted(CreatureModel::Nymph, 18, |v| {
                v.woman = true;
                v.build = build;
            });
            let (_, rig, _, _) = spawn_one(&look);
            assert!(rig.open_palms[GripSide::Left.index()]);
            assert!(!rig.open_palms[GripSide::Right.index()]);
            let [arm, fore, hand] = GripSide::Left.arm_chain().map(|j| j as usize);
            let span = rig.rest[fore].length() + rig.rest[hand].length();
            let frame = |time: f32, left_busy: bool| {
                let mut a = Anim::new(42, Vec3::ZERO);
                a.held_props[GripSide::Right.index()] = true;
                a.held_props[GripSide::Left.index()] = left_busy;
                let mut p = Pose::new();
                // A composed resting hand on the hip, not a neutral rig.
                p.r(
                    J::ArmL,
                    Quat::from_rotation_z(0.59) * fwd(-0.13) * Quat::from_rotation_y(-1.19),
                );
                p.r(J::ForeL, fwd(1.35));
                p.r(J::HandL, Quat::from_rotation_z(0.55));
                p.r(J::ArmR, fwd(0.7));
                p.r(J::ForeR, fwd(0.9));
                let resting = p.rot;
                rogue::contact_fidget(&mut p, &rig, &a, time, 1.0);
                for j in [J::ArmR, J::ForeR, J::HandR, J::Hips, J::LegL, J::LegR] {
                    assert_eq!(p.rot[j as usize], resting[j as usize]);
                }
                if left_busy {
                    assert_eq!(p.rot, resting, "occupied palm leaves the pose unchanged");
                }
                let wrist = rig.rest[arm]
                    + p.off[arm]
                    + p.rot[arm] * (rig.rest[fore] + p.rot[fore] * rig.rest[hand]);
                let orientation = p.rot[arm] * p.rot[fore] * p.rot[hand];
                (wrist, orientation)
            };
            let (at, orientation) = frame(5.5, false);
            assert!(at.x > rig.rest[arm].x + 0.25 * span);
            assert!(at.z > 0.4 * span);
            assert!((orientation * Vec3::NEG_X).z > 0.9);
            assert!((orientation * Vec3::NEG_Y).y > 0.9);
            let mut prev = frame(4.0, false);
            assert_eq!(prev, frame(5.5, true));
            for tick in 1..=150 {
                let next = frame(4.0 + tick as f32 * 0.02, false);
                assert!(prev.0.distance(next.0) < 0.06 * span);
                assert!(prev.1.angle_between(next.1) < 0.20);
                prev = next;
            }
            assert_eq!(prev, frame(7.0, true));
        }
    }

    #[test]
    fn troll_scratch_brings_free_claws_to_the_upper_scalp() {
        use crate::creatures::rogue_tests::points_under;
        for (woman, build) in [(false, 0), (false, 2), (true, 1), (true, 2)] {
            let look = Look::with_choice(
                CreatureModel::Troll,
                42,
                Some(Variant {
                    woman,
                    build,
                    ..default()
                }),
            );
            let (world, rig, _, meshes) = spawn_one(&look);
            let hand = rig.joint(J::HandL).unwrap();
            let tips: Vec<_> = points_under(&world, &meshes, hand)
                .into_iter()
                .filter(|v| v.y < -0.085)
                .collect();
            let scalp: Vec<_> = points_under(&world, &meshes, rig.joint(J::Head).unwrap())
                .into_iter()
                .filter(|v| v.x > 0.05 && v.y > 0.24 && v.z.abs() < 0.14)
                .collect();
            assert!(!tips.is_empty() && !scalp.is_empty());
            let frame = |time: f32, quiet: bool| {
                let mut anim = Anim::new(42, Vec3::ZERO);
                anim.seed = 0.0;
                anim.time = time;
                anim.quiet = quiet;
                pose(&rig, &mut anim, 0.0, 0.016, false, false)
            };
            let gap = |p: &Pose| {
                let local = |j: J| {
                    Affine3A::from_rotation_translation(
                        p.rot[j as usize],
                        rig.rest[j as usize] + p.off[j as usize],
                    )
                };
                let grip = local(J::ArmL) * local(J::ForeL) * local(J::HandL);
                let scale = world.get::<Transform>(hand).unwrap().scale;
                let to_head = local(J::Head).inverse() * grip;
                tips.iter()
                    .map(|tip| to_head.transform_point3(*tip * scale))
                    .flat_map(|tip| scalp.iter().map(move |at| tip.distance(*at)))
                    .fold(f32::INFINITY, f32::min)
            };
            assert!(gap(&frame(5.0, false)) > 0.20, "claws start at the side");
            assert!(gap(&frame(7.5, false)) > 0.20, "claws return to the side");
            let peak = frame(6.25, false);
            let distance = gap(&peak);
            assert!(
                distance < 0.055,
                "Troll woman={woman} build={build}: scalp gap {distance:.3}"
            );
            let quiet = frame(6.25, true);
            for j in [J::ArmR, J::ForeR, J::HandR] {
                assert!(
                    peak.rot[j as usize].angle_between(quiet.rot[j as usize]) < 0.01,
                    "the equipment hand stays in its resting pose"
                );
            }
        }
    }

    #[test]
    fn troll_scratch_yields_to_a_covered_head_and_an_attack() {
        let base = Look::of(CreatureModel::Troll, 42);
        let mut helmet = Equipment::default();
        helmet.select("helm").unwrap();
        for (look, action) in [
            (base.clone().equipped(helmet), None),
            (base, Some((Move::Strike, 0.26))),
        ] {
            let (_, rig, _, _) = spawn_one(&look);
            let mut anim = Anim::new(42, Vec3::ZERO);
            anim.seed = 0.0;
            anim.time = 6.25;
            anim.action = action;
            let mut quiet = Anim::new(42, Vec3::ZERO);
            quiet.seed = anim.seed;
            quiet.time = anim.time;
            quiet.action = anim.action;
            quiet.quiet = true;
            let active = pose(&rig, &mut anim, 0.0, 0.016, false, false);
            let reference = pose(&rig, &mut quiet, 0.0, 0.016, false, false);
            for j in [J::ArmL, J::ForeL, J::HandL] {
                assert!(active.rot[j as usize].angle_between(reference.rot[j as usize]) < 0.01);
            }
        }
    }

    #[test]
    fn troll_scratch_yields_to_an_occupied_left_grip() {
        let base = Look::of(CreatureModel::Troll, 42);
        let shield = Equipment {
            shield: Some(tor_protocol::livery::Livery::ROYAL),
            ..default()
        };
        for (label, look) in [
            ("left only", base.clone().with_grip_occupancy([false, true])),
            ("two grips", base.clone().with_grip_occupancy([true, true])),
            ("shield", base.clone().equipped(shield)),
        ] {
            let (_, rig, _, _) = spawn_one(&look);
            assert!(!rig.open_palms[GripSide::Left.index()]);
            assert!(rig.scalp_exposed);
            let frame = |quiet| {
                let mut a = Anim::new(42, Vec3::ZERO);
                a.seed = 0.0;
                a.time = 6.25;
                a.quiet = quiet;
                pose(&rig, &mut a, 0.0, 0.016, false, false)
            };
            let active = frame(false);
            let reference = frame(true);
            for j in [J::ArmL, J::ForeL, J::HandL] {
                let difference = active.rot[j as usize].angle_between(reference.rot[j as usize]);
                assert!(
                    difference < 0.01,
                    "{label}: {j:?} still reaches for the scalp ({difference:.3} rad)"
                );
            }
        }

        // The primary grip does not participate in this free-left gesture.
        let (_, bare, _, _) = spawn_one(&base);
        let (_, armed, _, _) = spawn_one(&base.with_grip_occupancy([true, false]));
        let frame = |rig: &Rig| {
            let mut a = Anim::new(42, Vec3::ZERO);
            a.seed = 0.0;
            a.time = 6.25;
            pose(rig, &mut a, 0.0, 0.016, false, false)
        };
        assert!(armed.open_palms[GripSide::Left.index()]);
        assert_eq!(frame(&bare).rot, frame(&armed).rot);
    }

    #[test]
    fn now_and_then_she_tosses_her_head() {
        let look = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let (_, rig, _, _) = spawn_one(&look);
        let seed = 0.25;
        // The toss peaks at the middle of its window in each 11-second beat.
        let at_beat = |beat: f32| (beat - (seed * 0.37f32).fract()).rem_euclid(1.0) * 11.0;
        let head = |time: f32| {
            let mut pose = Pose::new();
            idle(&mut pose, &rig, time, seed, 1.0, &Anim::new(0, Vec3::ZERO));
            pose.rot[J::Head as usize]
        };
        let tossed = head(at_beat(0.035));
        // Just after the toss, before her other motions have moved on.
        let calm = head(at_beat(0.08));
        assert!(
            tossed.angle_between(calm) > 0.25,
            "the toss turns her head well aside: {}",
            tossed.angle_between(calm)
        );
    }

    #[test]
    fn her_walk_places_her_feet_nearer_the_line_of_travel() {
        let narrowing = |woman: bool| {
            let look = Look::with_choice(
                CreatureModel::Human,
                7,
                Some(Variant { woman, ..default() }),
            );
            let (_, rig, _, _) = spawn_one(&look);
            let mut walking = Anim::new(7, Vec3::ZERO);
            walking.speed = 1.0;
            let rest = biped_rest_contacts(&rig);
            let planned = biped_walk_contacts(&rig, &walking);
            planned[0].x.abs() / rest[0].x.abs()
        };
        assert!(narrowing(true) < 0.8, "her feet track nearer the line");
        assert!(
            (narrowing(false) - 1.0).abs() < 1e-4,
            "his stay under his hips"
        );
    }

    #[test]
    fn xeroc_ambush_reaches_with_open_fangs_before_clamping() {
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Xeroc, 42));
        let animation = Anim::new(42, Vec3::ZERO);
        let ambush = Move::for_ability("rogue.ambush_from_guise", None);
        let hit = ambush.impact();
        let sample = |motion, phase| {
            let mut p = Pose::new();
            quad_pose(
                &mut p,
                &rig,
                0.0,
                0.0,
                0.0,
                motion,
                phase,
                true,
                0.,
                HandAvailability::new(&rig, [false; 2]),
            );
            p
        };
        let rest = sample(None, 0.0);
        let open = sample(Some(ambush), hit - 0.08);
        let contact = sample(Some(ambush), hit);
        let closed = sample(Some(ambush), hit + 0.17);
        let jaw = |p: &Pose| p.rot[J::Jaw as usize].angle_between(rest.rot[J::Jaw as usize]);
        assert!(
            jaw(&open) > 0.8,
            "the windup must expose both rows of fangs"
        );
        assert!(
            jaw(&contact) > 0.4,
            "the ambush must reach the target before clamping, got {}",
            jaw(&contact)
        );
        assert!(
            jaw(&closed) < 0.16,
            "the jaws should clamp in the follow-through"
        );
        assert!(
            contact.off[J::Neck as usize].z > 0.08,
            "reach should come from an extending head, not just the whole root"
        );
        for leg in walk_legs(&rig, &animation).into_iter().flatten() {
            let slip = (posed_ankle(&contact, &rig, leg) - posed_ankle(&rest, &rig, leg)).length();
            assert!(slip < 0.05, "{:?} ambush pad slipped {slip}", leg.foot);
        }
        let normal_bite = sample(Some(Move::Strike), hit);
        assert_eq!(normal_bite.off[J::Neck as usize], Vec3::ZERO);
        for phase in [0.0, 1.0] {
            let end = sample(Some(ambush), phase);
            assert_eq!(end.off, rest.off, "cue boundary {phase} must not pop");
            assert!(jaw(&end) < 1e-5);
        }
    }

    #[test]
    fn amphibian_local_support_preserves_authored_lateral_foot_landmarks() {
        let mut failures = Vec::new();
        for model in [CreatureModel::Aquator, CreatureModel::Xeroc] {
            let (_, rig, _, _) = spawn_one(&Look::of(model, 42));
            let animation = Anim::new(42, Vec3::ZERO);
            // A stationary guarded action invokes the local solver at full
            // support weight; no walking-memory target can mask this path.
            let mut pose = Pose::new();
            quad_pose(
                &mut pose,
                &rig,
                0.0,
                0.0,
                0.0,
                Some(Move::Step),
                0.4,
                true,
                0.,
                HandAvailability::new(&rig, [false; 2]),
            );
            let mut checked = 0;
            for leg in walk_legs(&rig, &animation).into_iter().flatten() {
                let actual = posed_ankle(&pose, &rig, leg);
                if (actual.x - leg.rest.x).abs() > 0.002 {
                    failures.push(format!(
                        "{model:?} {:?}: posed x={:.5}, authored x={:.5}",
                        leg.foot, actual.x, leg.rest.x
                    ));
                }
                checked += 1;
            }
            assert_eq!(checked, 4, "{model:?} needs four supporting limbs");
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}

#[cfg(test)]
mod cloak_pacing_tests {
    use super::CloakPacing;

    #[test]
    fn priority_slots_follow_motion_without_starving_reordered_crowds() {
        use super::{cloak_weight, Anim, CloakSlots, Entity, Vec3};
        let mut app = bevy::prelude::App::new();
        let player = app.world_mut().spawn_empty().id();
        let ids: [Entity; 18] = std::array::from_fn(|_| app.world_mut().spawn_empty().id());
        let mut age = [0; 18];
        let mut count = [0; 18];
        let mut anim = Anim::new(1, Vec3::ZERO);
        let idle = cloak_weight(&anim, Vec3::ZERO, false);
        let moving = cloak_weight(&anim, Vec3::X, false);
        let close = cloak_weight(&anim, Vec3::ZERO, true);
        anim.hit(0.0);
        let hit = cloak_weight(&anim, Vec3::ZERO, true);
        assert!(hit > moving && hit > close && moving > idle && close > idle);
        for frame in 0..180 {
            let mut slots = CloakSlots::default();
            for j in 0..18 {
                let i = (j + frame) % 18;
                slots.offer(
                    ids[i],
                    age[i],
                    match i {
                        0 => hit,
                        1 => moving,
                        2 => close,
                        _ => idle,
                    },
                );
            }
            assert!(slots.fits(player, true));
            assert!(!slots.fits(player, false));
            let mut fitted = 0;
            for i in 0..18 {
                if slots.fits(ids[i], false) {
                    fitted += 1;
                    age[i] = 0;
                    count[i] += 1;
                } else {
                    age[i] += 1;
                    assert!(age[i] < 18, "starved wearer {i}");
                }
            }
            assert_eq!(fitted, 2);
        }
        assert!(
            count[0] > count[1] && count[1] > count[3] && count[2] > count[3],
            "{count:?}"
        );
    }

    #[test]
    fn idle_fit_deadlines_survive_slot_churn_and_slow_frames() {
        let mut anim = super::Anim::new(3, bevy::prelude::Vec3::ZERO);
        let mut advance =
            |eligible, dt| super::fit_idle_layer(&mut anim.idle_cloak_wait, eligible, false, dt);
        assert!(advance(true, 0.016));
        assert!(!advance(true, 0.016));
        assert!(!advance(true, 0.016));
        assert!(advance(true, 0.016));
        assert!(!advance(true, 0.060));
        assert!(advance(true, 0.060));
        assert!(advance(false, 0.016));
        assert!(advance(true, 0.016));
    }

    #[test]
    fn an_interval_of_zero_fits_every_wearer_every_frame() {
        let mut pacing = CloakPacing::every(0);
        for _ in 0..5 {
            assert!((0..4).all(|ordinal| pacing.fits(ordinal)));
            pacing.finish_frame(4);
        }
    }

    #[test]
    fn new_or_growing_crowds_do_not_repeat_a_previous_slot() {
        for previous in [0, 1, 3] {
            let mut pacing = CloakPacing::every(1);
            if previous != 0 {
                pacing.finish_frame(previous);
            }
            let selected: Vec<_> = (0..8).filter(|&ordinal| pacing.fits(ordinal)).collect();
            assert_eq!(selected.len(), 1, "previous {previous}: {selected:?}");
        }
    }

    #[test]
    fn a_crowd_returning_after_an_empty_frame_keeps_the_budget() {
        let mut pacing = CloakPacing::every(1);
        pacing.finish_frame(5);
        pacing.finish_frame(0);
        let selected: Vec<_> = (0..5).filter(|&ordinal| pacing.fits(ordinal)).collect();
        assert_eq!(selected, vec![0]);
    }

    #[test]
    fn crowd_changes_keep_interval_slots_and_resume_fair_turns() {
        for interval in [2, 3] {
            let mut pacing = CloakPacing::every(interval);
            for wearers in [0, 8, 1, 8, 0, 5, 2, 7] {
                let count = (0..wearers).filter(|&ordinal| pacing.fits(ordinal)).count();
                assert!(count <= 1);
                if !pacing.frame.is_multiple_of(interval) {
                    assert_eq!(count, 0);
                }
                pacing.finish_frame(wearers);
            }
            let mut fitted = [0; 7];
            for _ in 0..interval * 7 {
                for ordinal in 0..7 {
                    if pacing.fits(ordinal) {
                        fitted[ordinal as usize] += 1;
                    }
                }
                pacing.finish_frame(7);
            }
            assert_eq!(fitted, [1; 7]);
        }
    }

    #[test]
    fn paced_wearers_take_turns_one_per_slot() {
        for (interval, wearers) in [(1, 1), (1, 3), (2, 1), (2, 5), (3, 4)] {
            let mut pacing = CloakPacing::every(interval);
            pacing.finish_frame(wearers);
            let mut fitted = vec![0; wearers as usize];
            let frames = interval * wearers * 3;
            for _ in 0..frames {
                let now: Vec<u32> = (0..wearers)
                    .filter(|&ordinal| pacing.fits(ordinal))
                    .collect();
                assert!(now.len() <= 1, "at most one fit in a frame");
                for ordinal in now {
                    fitted[ordinal as usize] += 1;
                }
                pacing.finish_frame(wearers);
            }
            assert!(
                fitted.iter().all(|&count| count == 3),
                "interval {interval}, {wearers} wearers: {fitted:?}"
            );
        }
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;

    #[test]
    fn walking_cues_follow_a_corner_unless_directed_at_a_target() {
        for cue in [Move::Focus, Move::Gesture] {
            for hz in [30, 60] {
                let (mut app, root) = crate::creatures::rogue_tests::animate_look(
                    Look::of(CreatureModel::Human, 9),
                    32,
                    |i| Vec3::Z * (i as f32 * 0.03),
                );
                let dt = 1.0 / hz as f32;
                app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                    std::time::Duration::from_secs_f32(dt),
                ));
                app.world_mut().get_mut::<Anim>(root).unwrap().act(cue);
                for _ in 0..hz / 5 {
                    app.world_mut()
                        .get_mut::<Transform>(root)
                        .unwrap()
                        .translation
                        .x += 2.0 * dt;
                    app.update();
                }
                let anim = app.world().get::<Anim>(root).unwrap();
                assert!(anim.action.is_some() && anim.contacts.blend > 0.9);
                assert!(anim.yaw.sin() > 0.98, "{cue:?} {hz} Hz yaw {}", anim.yaw);

                // Same path, now with a target straight ahead on the old heading.
                app.world_mut()
                    .get_mut::<Anim>(root)
                    .unwrap()
                    .act_facing(cue, Some(0.0));
                for _ in 0..hz / 5 {
                    app.world_mut()
                        .get_mut::<Transform>(root)
                        .unwrap()
                        .translation
                        .x += 2.0 * dt;
                    app.update();
                }
                let anim = app.world().get::<Anim>(root).unwrap();
                assert!(anim.action.is_some() && anim.yaw.cos() > 0.98);
            }
        }
    }

    #[test]
    fn distant_idle_cloaks_share_work_without_skipping_visible_motion() {
        let model = CreatureModel::Human;
        // A fitted torso still needs CPU contact work.
        let mut look = Look::of(model, 9);
        look.equipment.select("ring-mail").unwrap();
        let (mut app, root) = crate::creatures::rogue_tests::animate_look(look, 2, |_| Vec3::ZERO);
        app.init_resource::<MotionProfile>();
        app.insert_resource(crate::render_profile::RenderProfile::full());
        let world = app.world_mut();
        let camera = world
            .spawn((Camera3d::default(), GlobalTransform::from_xyz(0., 0., 34.)))
            .id();
        let label = world.spawn_empty().id();
        let ring = world.spawn_empty().id();
        world.entity_mut(root).insert(crate::ActorBody {
            appearance: crate::creatures::BodyAppearance::new(model, None, None),
            appearance_key: String::new(),
            wearing: default(),
            hostile: false,
            goal: Vec3::ZERO,
            walk: default(),
            own: false,
            label,
            ring,
            name: String::new(),
            height: 1.8,
        });
        let fits = |app: &mut App| {
            app.update();
            let p = app.world().resource::<MotionProfile>();
            assert_eq!((p.rigs, p.cloak_wearers), (1, 1));
            p.cloak_fits
        };
        assert_eq!(fits(&mut app), 1, "fit on entering distant idle");
        assert_eq!(app.world().resource::<MotionProfile>().skinned_cloaks, 0);
        let mut reused = 0;
        let history: Vec<_> = (0..12)
            .map(|_| {
                let scheduled = fits(&mut app);
                reused += app.world().resource::<MotionProfile>().cloak_reuses;
                scheduled
            })
            .collect();
        assert!(
            reused > 0,
            "small idle swings should reuse the last fitted sheet"
        );
        assert!(
            history.windows(3).all(|w| w.contains(&1)),
            "bounded wait: {history:?}"
        );
        assert!(
            history.iter().sum::<usize>() <= 5,
            "idle budget: {history:?}"
        );
        app.insert_resource(
            crate::render_profile::RenderProfile::parse(false, "full,cloaks=0").unwrap(),
        );
        assert!(
            (0..4).all(|_| fits(&mut app) == 1),
            "explicit full-rate reference"
        );
        assert_eq!(app.world().resource::<MotionProfile>().cloak_reuses, 0);
        assert_eq!(app.world().resource::<MotionProfile>().skinned_cloaks, 0);
        app.insert_resource(crate::render_profile::RenderProfile::full());
        app.world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .snap(Vec3::ZERO);
        assert_eq!(fits(&mut app), 1, "re-entry");
        app.world_mut()
            .get_mut::<crate::ActorBody>(root)
            .unwrap()
            .own = true;
        assert!((0..4).all(|_| fits(&mut app) == 1), "player");
        assert_eq!(
            app.world().resource::<MotionProfile>().cloak_reuses,
            0,
            "player without projection"
        );
        app.world_mut()
            .get_mut::<crate::ActorBody>(root)
            .unwrap()
            .own = false;
        *app.world_mut().get_mut::<GlobalTransform>(camera).unwrap() = GlobalTransform::IDENTITY;
        assert!((0..4).all(|_| fits(&mut app) == 1), "close-up");
        assert_eq!(app.world().resource::<MotionProfile>().cloak_reuses, 0);
        assert_eq!(app.world().resource::<MotionProfile>().skinned_cloaks, 0);
        *app.world_mut().get_mut::<GlobalTransform>(camera).unwrap() =
            GlobalTransform::from_xyz(0., 0., 34.);
        app.world_mut().get_mut::<Anim>(root).unwrap().hit(0.0);
        assert!((0..4).all(|_| fits(&mut app) == 1), "hurt");
        for i in 1..35 {
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation
                .z = i as f32 * 0.03;
            assert_eq!(fits(&mut app), 1, "walking");
        }
        app.world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .die(false, 0.0);
        assert!((0..4).all(|_| fits(&mut app) == 1), "death");
    }

    #[test]
    fn uneven_samples_recover_constant_acceleration_after_two_intervals() {
        let mut history = None;
        let mut t = 0.0;
        for (i, dt) in [0.0, 0.016, 0.033, 0.022, 0.016].into_iter().enumerate() {
            t += dt;
            let a = sample_acceleration(&mut history, Vec3::X * (t * t), dt);
            let expected = if i < 2 { 0.0 } else { 2.0 };
            assert!((a.x - expected).abs() < 1e-4, "{a:?}");
        }
    }

    #[test]
    fn idle_hair_builds_contacts_only_when_scheduled() {
        check_idle_hair(34., None, ContactDetail::Distant, ContactDetail::Distant);
    }

    #[test]
    fn idle_hair_uses_render_pixels_until_the_actor_moves() {
        // At nine units the figure spans 116 or 135 render pixels.
        check_idle_hair(
            9.,
            Some(480),
            ContactDetail::Distant,
            ContactDetail::Surface,
        );
        check_idle_hair(9., Some(560), ContactDetail::Chains, ContactDetail::Surface);
        // Beyond six heights an active lock still uses the eight-pass chain.
        check_idle_hair(
            12.,
            Some(480),
            ContactDetail::Distant,
            ContactDetail::Chains,
        );
    }

    fn check_idle_hair(
        distance: f32,
        height: Option<u32>,
        idle: ContactDetail,
        active: ContactDetail,
    ) {
        let look = Look::with_choice(
            CreatureModel::Nymph,
            9,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let (mut app, root) = crate::creatures::rogue_tests::animate_look(look, 4, |_| Vec3::ZERO);
        app.init_resource::<MotionProfile>();
        app.insert_resource(crate::creatures::hair_budget::HairSolving::Background);
        let world = app.world_mut();
        world.insert_resource(crate::render_profile::RenderProfile::low());
        let mut camera = Camera::default();
        if let Some(height) = height {
            camera.viewport = Some(bevy::camera::Viewport {
                physical_size: UVec2::new(16 * height / 9, height),
                ..default()
            });
            camera.computed.clip_from_view = Projection::default().get_clip_from_view();
        }
        world.spawn((
            Camera3d::default(),
            camera,
            GlobalTransform::from_xyz(0., 0., distance),
        ));
        let label = world.spawn_empty().id();
        let ring = world.spawn_empty().id();
        world.entity_mut(root).insert(crate::ActorBody {
            appearance: BodyAppearance::new(CreatureModel::Nymph, None, None),
            appearance_key: String::new(),
            wearing: default(),
            hostile: false,
            goal: Vec3::ZERO,
            walk: default(),
            own: false,
            label,
            ring,
            name: String::new(),
            height: 1.8,
        });
        app.update();
        let finish = |app: &mut App| {
            let mut rig = app.world_mut().get_mut::<Rig>(root).unwrap();
            let hair = rig.hair.as_mut().unwrap();
            hair.receive(true)
                .flatten()
                .expect("scheduled hair fit")
                .detail
        };
        assert_eq!(finish(&mut app), idle);
        app.update();
        let p = app.world().resource::<MotionProfile>();
        assert_eq!((p.hair_wearer_frames, p.hair_idle_deferrals), (1, 1));
        assert_eq!(p.hair_contact_frames, 0);
        app.world_mut()
            .get_mut::<Transform>(root)
            .unwrap()
            .translation
            .x += 0.05;
        app.update();
        assert_eq!(
            app.world().resource::<MotionProfile>().hair_contact_frames,
            1
        );
        assert_eq!(finish(&mut app), active);
    }

    #[test]
    fn parked_rig_ages_reactions_without_publishing_poses_then_resumes() {
        let (mut app, root) =
            crate::creatures::rogue_tests::animate_look(Look::of(CreatureModel::Orc, 9), 2, |_| {
                Vec3::ZERO
            });
        app.init_resource::<MotionProfile>();
        app.update();
        assert_eq!(app.world().resource::<MotionProfile>().rigs, 1);
        app.world_mut().get_mut::<Anim>(root).unwrap().hurt = Some(0.39);
        app.world_mut().entity_mut(root).insert(Parked);
        app.update();
        assert_eq!(app.world().resource::<MotionProfile>().rigs, 0);
        assert!(app.world().get::<Anim>(root).unwrap().hurt.is_none());
        app.world_mut().entity_mut(root).remove::<Parked>();
        app.update();
        assert_eq!(app.world().resource::<MotionProfile>().rigs, 1);
    }

    #[test]
    fn held_frame_clears_profile_and_profile_is_optional() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<Assets<Mesh>>()
            .insert_resource(MotionProfile {
                rigs: 9,
                hip_wearers: 1,
                hip_fits: 1,
                hip_reuses: 1,
                hip_bound_reuses: 1,
                cloak_wearers: 1,
                hair_chain_solves: 1,
                hair_distant_solves: 1,
                hair_wearer_frames: 1,
                hair_contact_frames: 1,
                hair_idle_deferrals: 1,
                hair_mesh_reuses: 1,
                cloak_fits: 1,
                cloak_reuses: 1,
                skinned_cloaks: 1,
                phases: [std::time::Duration::from_secs(1); 4],
                hair_phases: [std::time::Duration::from_secs(1); 4],
            })
            .add_systems(Update, animate);
        app.update();
        assert_eq!(
            *app.world().resource::<MotionProfile>(),
            MotionProfile::default()
        );
        app.world_mut().remove_resource::<MotionProfile>();
        app.update();
    }
}

#[cfg(test)]
mod ghost_idle_tests {
    use super::*;
    use crate::creatures::rogue_tests::spawn_one;

    #[test]
    fn gliding_ghosts_bank_into_bends_and_level_after_stopping() {
        use crate::creatures::rogue_tests::animate_look;
        let bank = |side: f32| {
            let look = Look::with_choice(
                CreatureModel::SolidGhost,
                42,
                Some(Variant {
                    woman: true,
                    ..default()
                }),
            );
            let step = 0.025;
            let bend = 24;
            let (mut app, root) = animate_look(look, bend, |frame| Vec3::Z * (frame as f32 * step));
            let torso = app
                .world()
                .get::<Rig>(root)
                .unwrap()
                .joint(J::Torso)
                .unwrap();
            let direction = Vec3::new(side * 0.866, 0.0, 0.5).normalize();
            let tilt =
                |app: &App| (app.world().get::<Transform>(torso).unwrap().rotation * Vec3::Y).x;
            let before = tilt(&app);
            let sample = |app: &mut App, frames: std::ops::Range<usize>| {
                for frame in frames {
                    app.world_mut()
                        .get_mut::<Transform>(root)
                        .unwrap()
                        .translation = Vec3::Z * (bend as f32 * step)
                        + direction * ((frame.min(46) - bend) as f32 * step);
                    app.update();
                }
                tilt(app)
            };
            let entry = sample(&mut app, bend..bend + 2);
            let turning = sample(&mut app, bend + 2..32);
            let settled = sample(&mut app, 32..96);
            [before, entry, turning, settled]
        };
        let straight = bank(0.0);
        for side in [-1.0, 1.0] {
            let [before, entry, turning, settled] = bank(side);
            assert!((entry - before).abs() < 0.05, "bank entry must not snap");
            assert!(
                (turning - straight[2]) * side > 0.035,
                "right/left bend did not bank: {turning}"
            );
            assert!(
                (settled - straight[3]).abs() < 0.006,
                "the ghost must level after a stop"
            );
        }
    }

    #[test]
    fn unarmed_ghost_touch_reaches_on_the_same_cue_without_a_weapon_windup() {
        let strike = Move::for_ability("basic_melee", None);
        assert_eq!(strike, strike.for_body(CreatureModel::Ghost, true));
        assert_eq!(strike, strike.for_body(CreatureModel::Human, false));
        for model in [CreatureModel::Ghost, CreatureModel::SolidGhost] {
            let touch = strike.for_body(model, false);
            assert_eq!(touch.duration(), strike.duration());
            assert_eq!(touch.impact(), strike.impact());

            for woman in [false, true] {
                let look = Look::with_choice(model, 42, Some(Variant { woman, ..default() }));
                let (_, rig, _, _) = spawn_one(&look);
                let mut a = Anim::new(42, Vec3::ZERO);
                let idle = pose(&rig, &mut a, 0.0, 0.0, false, false);
                a.action = Some((touch, 0.0));
                let start = pose(&rig, &mut a, 0.0, 0.0, false, false);
                let arm = J::ArmR as usize;
                assert!(
                    start.rot[arm].angle_between(idle.rot[arm]) < 0.01,
                    "{model:?}/{woman}: the cue should not snap out of hover"
                );
                a.action = Some((touch, touch.impact()));
                let contact = pose(&rig, &mut a, 0.0, 0.0, false, false);
                assert!(
                    (contact.rot[arm] * Vec3::NEG_Y).z > 0.70,
                    "palm toward the target"
                );
                assert!(contact.off[J::Lift as usize].z > 0.16, "advance into touch");
            }
        }
    }

    #[test]
    fn resting_ghosts_drift_without_the_weight_shift_of_a_standing_humanoid() {
        for model in [CreatureModel::Ghost, CreatureModel::SolidGhost] {
            for woman in [false, true] {
                let look = Look::with_choice(model, 42, Some(Variant { woman, ..default() }));
                let (_, rig, _, _) = spawn_one(&look);
                let mut a = Anim::new(42, Vec3::ZERO);
                let mut offsets = Vec::new();
                for sample in 0..14 {
                    a.time = 0.25 + sample as f32 * 0.27;
                    let state = pose(&rig, &mut a, 0.0, 0.0, false, false);
                    let hips_up = state.rot[J::Hips as usize] * Vec3::Y;
                    assert!(
                        hips_up.x.abs() < 0.005,
                        "{model:?}/{woman}: a hovering body must not shift weight onto a knee"
                    );
                    offsets.push(state.off[J::Lift as usize].x);
                }
                let span = offsets.iter().copied().fold(f32::NEG_INFINITY, f32::max)
                    - offsets.iter().copied().fold(f32::INFINITY, f32::min);
                assert!(
                    span > 0.028,
                    "{model:?}/{woman}: the whole figure should drift"
                );
            }
        }
    }
}
