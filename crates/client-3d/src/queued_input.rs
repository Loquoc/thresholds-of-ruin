//! One buffered action: what the player asked for while the last turn was
//! still being answered or acted out.
//!
//! Every monster's turn is animated after the server has already settled it,
//! so in a fight most taps land while something is still playing. Those taps
//! are kept, never discarded: the newest one waits here, the scene catches up,
//! and the action is sent from the caught-up disclosure without a second tap.
//!
//! Waiting must not turn into acting blind. A buffered action is dropped, with
//! a message, when what arrived meanwhile would change the player's mind: a
//! new hostile, badly falling health, or a scene its target no longer fits.
use crate::{settings, Game, Net};
use bevy::prelude::*;
use std::collections::HashSet;
use tor_client_3d_model::{AbilityTarget, Cmd, ProjectileStep, View};
use tor_protocol::ActorTarget;

/// Forget an action the server has kept waiting this long, in seconds.
const EXPIRES_SECONDS: f32 = 4.0;
/// How long an answered turn may play before a waiting action cuts it short.
const GRACE_SECONDS: f32 = 0.2;

pub(crate) struct Queued {
    command: Cmd,
    /// Chain onto a walk still playing, as a tapped step or journey does.
    chains: bool,
    age: f32,
    /// Seconds since the server was ready for it.
    ready_for: f32,
    /// The disclosure it was chosen from.
    context: tor_protocol::StreamContext,
    branch: tor_protocol::BranchId,
    feet: IVec3,
    in_view: HashSet<ActorTarget>,
    hp: Option<(u64, u64)>,
}

/// Whether an action may wait. Choices from a server page name a position in
/// a list that may have changed, and typed or uploaded content stays with the
/// editor that owns it.
pub(crate) fn can_wait(command: &Cmd) -> bool {
    match command {
        Cmd::Capture(_) | Cmd::Note { .. } | Cmd::RenamePlace { .. } => false,
        Cmd::Advancement(text) => text == "overview",
        Cmd::Projectile(step) => matches!(
            step,
            ProjectileStep::Start(_) | ProjectileStep::Fire(_) | ProjectileStep::FireCell(_)
        ),
        _ => true,
    }
}

/// Reading a page changes nothing, so nothing in the world can make it unwise.
fn only_reads(command: &Cmd) -> bool {
    matches!(command, Cmd::Chart(_) | Cmd::Advancement(_) | Cmd::Control)
}

/// Aimed relative to where the character stood.
fn aimed_from_feet(command: &Cmd) -> bool {
    matches!(
        command,
        Cmd::ZapCell(..)
            | Cmd::Zap(..)
            | Cmd::Ability(_, AbilityTarget::Cell(_) | AbilityTarget::Direction(_))
            | Cmd::Projectile(ProjectileStep::Fire(_) | ProjectileStep::FireCell(_))
    )
}

impl Queued {
    pub(crate) fn new(command: Cmd, chains: bool, view: &View, feet: IVec3) -> Self {
        Self {
            command,
            chains,
            age: 0.0,
            ready_for: 0.0,
            context: view.context.clone(),
            branch: view.branch.clone(),
            feet,
            in_view: settings::in_view(view),
            hp: view.hp,
        }
    }

    /// Why this action no longer means what the player meant by it.
    fn refusal(&self, view: &View, feet: IVec3) -> Option<&'static str> {
        if only_reads(&self.command) {
            return None;
        }
        if self.context != view.context || self.branch != view.branch {
            return Some("The scene changed before you could act.");
        }
        if aimed_from_feet(&self.command) && self.feet != feet {
            return Some("You moved before you could aim. Choose again.");
        }
        if settings::newcomers(&self.in_view, view).any(|actor| actor.hostile) {
            return Some("Something hostile appears!");
        }
        // Only on the crossing: a fight already going badly keeps its input.
        let badly = |(hp, most): (u64, u64)| hp * 3 < most;
        match (self.hp, view.hp) {
            (Some(before), Some(now)) if badly(now) && !badly(before) => {
                Some("You are badly hurt!")
            }
            _ => None,
        }
    }
}

/// Send the waiting action once the server is ready and the scene shows what
/// already happened. Runs after playback advances and before new input.
pub(crate) fn flush(time: Res<Time>, net: Res<Net>, mut game: ResMut<Game>) {
    if game.queued.is_none() {
        return;
    }
    let game = &mut *game;
    let Some(mut queued) = game.queued.take() else {
        return;
    };
    queued.age += time.delta_secs();
    if game.fatal || queued.age > EXPIRES_SECONDS {
        return;
    }
    if game.busy {
        game.queued = Some(queued);
        return;
    }
    let chains = queued.chains && game.playback.quiet() && game.playback.within_lead();
    let shown = game.playback.drained() && game.presentation_queue.is_empty();
    if !shown && !chains {
        // Let a fresh answer read as an action before cutting it short.
        queued.ready_for += time.delta_secs();
        if queued.ready_for >= GRACE_SECONDS {
            game.catch_up();
        }
        game.queued = Some(queued);
        return;
    }
    let Some(view) = &game.view else {
        return;
    };
    if let Some(reason) = queued.refusal(view, game.feet_world) {
        game.status = reason.into();
        return;
    }
    game.dispatch(&net, queued.command);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::sync::mpsc::Receiver;
    use tor_client_3d_model::Input;
    use tor_client_common::compositor::{ActorSpan, SpanEnd, SpanKind};
    use tor_protocol::Direction;

    /// A fight in progress: another creature's strike is still playing.
    fn fighting() -> (App, Receiver<Input>) {
        let (net, sent) = crate::net::test_channel();
        let mut view = crate::test_support::view(7);
        view.has_control = true;
        view.can_act = true;
        view.hp = Some((20, 30));
        let mut game = Game {
            view: Some(view),
            ..default()
        };
        game.playback.advance(1.0, false);
        play(&mut game, 0, 300);
        let mut app = App::new();
        app.insert_resource(net)
            .insert_resource(game)
            .init_resource::<Time>()
            .add_systems(Update, flush);
        (app, sent)
    }

    fn play(game: &mut Game, index: usize, until: u64) {
        let activity = tor_client_3d_model::Activity {
            generation: 1,
            tick: Some(until),
            spans: vec![(
                index,
                ActorSpan {
                    actor: ActorTarget::from_digest([9; 32]),
                    kind: SpanKind::Step {
                        from: None,
                        to: None,
                    },
                    start: until - 100,
                    end: SpanEnd::Exact(until),
                    frame: 1,
                    strikes: Vec::new(),
                },
            )],
        };
        // Something other than a quiet walk is still to be shown.
        let blow = crate::net::Happening::Died(ActorTarget::from_digest([9; 32]));
        game.playback.time_view(&activity, vec![blow.into()], 0.0);
        assert!(!game.playback.drained());
    }

    fn ask(app: &mut App, command: Cmd) -> bool {
        app.world_mut()
            .resource_scope(|world, mut game: Mut<Game>| {
                game.send(world.resource::<Net>(), command)
            })
    }

    /// One frame, with what the skip made due released as play does.
    fn frame(app: &mut App, seconds: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(seconds));
        app.world_mut().resource_mut::<Game>().playback.release();
        app.update();
    }

    #[test]
    fn an_action_during_a_monsters_turn_is_sent_once_without_a_second_tap() {
        let (mut app, mut sent) = fighting();
        assert!(!ask(&mut app, Cmd::Wait));
        assert!(sent.try_recv().is_err(), "nothing acts on an unseen turn");
        frame(&mut app, 0.05);
        assert!(matches!(sent.try_recv().unwrap().command, Cmd::Wait));
        frame(&mut app, 0.05);
        assert!(sent.try_recv().is_err());
    }

    #[test]
    fn the_newest_action_while_the_server_answers_is_the_one_sent() {
        let (mut app, mut sent) = fighting();
        app.world_mut().resource_mut::<Game>().busy = true;
        ask(&mut app, Cmd::Wait);
        ask(&mut app, Cmd::Move(Direction::North));
        frame(&mut app, 0.05);
        assert!(sent.try_recv().is_err());
        app.world_mut().resource_mut::<Game>().busy = false;
        // The fresh answer plays for a moment, then gives way.
        for _ in 0..6 {
            frame(&mut app, 0.05);
        }
        assert!(matches!(
            sent.try_recv().unwrap().command,
            Cmd::Move(Direction::North)
        ));
        assert!(sent.try_recv().is_err());
    }

    #[test]
    fn a_waiting_action_yields_to_news_the_player_has_not_seen() {
        let foe = |view: &mut View| {
            let mut actor = crate::test_support::actor(3);
            actor.hostile = true;
            view.actors.push(actor);
        };
        let wounded = |view: &mut View| view.hp = Some((9, 30));
        let elsewhere = |view: &mut View| view.context.epoch += 1;
        let scratched = |view: &mut View| view.hp = Some((15, 30));
        type Change = fn(&mut View);
        let cases: [(Change, bool); 4] = [
            (foe, false),
            (wounded, false),
            (elsewhere, false),
            (scratched, true),
        ];
        for (index, (change, acts)) in cases.into_iter().enumerate() {
            let (mut app, mut sent) = fighting();
            app.world_mut().resource_mut::<Game>().busy = true;
            ask(&mut app, Cmd::Wait);
            {
                let mut game = app.world_mut().resource_mut::<Game>();
                game.busy = false;
                game.catch_up();
                change(game.view.as_mut().unwrap());
            }
            frame(&mut app, 0.05);
            assert_eq!(sent.try_recv().is_ok(), acts, "case {index}");
            let game = app.world().resource::<Game>();
            assert!(game.queued.is_none(), "case {index}");
            assert_eq!(game.status.is_empty(), acts, "case {index}");
        }
    }

    #[test]
    fn a_shot_aimed_from_another_cell_is_not_fired() {
        let (mut app, mut sent) = fighting();
        ask(
            &mut app,
            Cmd::Projectile(ProjectileStep::FireCell([2, 0, 0])),
        );
        app.world_mut().resource_mut::<Game>().feet_world.x += 1;
        frame(&mut app, 0.05);
        assert!(sent.try_recv().is_err());
        assert!(app.world().resource::<Game>().queued.is_none());
    }

    #[test]
    fn page_choices_and_stale_requests_never_wait() {
        let (mut app, mut sent) = fighting();
        ask(&mut app, Cmd::Projectile(ProjectileStep::Choose(1)));
        assert!(app.world().resource::<Game>().queued.is_none());
        app.world_mut().resource_mut::<Game>().busy = true;
        ask(&mut app, Cmd::Wait);
        frame(&mut app, EXPIRES_SECONDS + 0.1);
        app.world_mut().resource_mut::<Game>().busy = false;
        frame(&mut app, 0.05);
        assert!(sent.try_recv().is_err());
    }
}
