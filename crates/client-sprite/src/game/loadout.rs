//! Carry player preferences only for this character. The session owns the
//! projectile menu. Even the shortest tap must use the current offers.
use super::*;
use tor_client_3d_model::ProjectileStep as Step;
use tor_protocol::ActorTarget;

#[derive(Default)]
pub struct Loadout {
    pub quiver: Option<ItemTarget>,
    pub secondary: Option<ItemTarget>,
    rotation: Option<Rotation>,
    preparing: Option<Preparation>,
    // Commit an explicit selection only after the delivery is accepted.
    choice: Option<ItemTarget>,
}

struct Preparation {
    intent: Intent,
    stage: Stage,
    remaining: usize,
    pages: ChoicePages,
}

// An inventory scan can return no compatible stacks yet still have a
// continuation. Keep only the bounds of the pages that have real choices.
#[derive(Default)]
struct ChoicePages {
    index: usize,
    first: Option<usize>,
    last: usize,
}

impl ChoicePages {
    fn turn(&mut self, forward: bool) -> Step {
        if forward {
            self.index += 1;
            Step::Next
        } else {
            self.index = self.index.saturating_sub(1);
            Step::Previous
        }
    }
}

#[derive(Clone, Copy)]
enum Intent {
    // The Skills menu still requires an explicit choice and aim.
    Browse,
    Quiver,
    Shoot(Position, ActorTarget),
}

enum Stage {
    Manual,
    Launcher,
    Scan,
    Rewind,
    Picker { forward: bool },
    Armed(ItemTarget),
    Cancel,
}

enum Advance {
    Send(Step),
    Ask,
    Aim(Position),
    Stow(ItemTarget),
    Abort(&'static str),
}

impl Loadout {
    pub(super) fn observe(&mut self, v: &View, changed: bool) {
        let carried = |id: &ItemTarget| v.inventory.iter().any(|i| i.id == *id);
        self.quiver = self.quiver.filter(carried);
        self.secondary = self.secondary.filter(carried);
        if changed || !v.picture_current || !v.has_control || v.hud.finished() {
            self.interrupt();
        }
    }

    pub(super) fn stop_swap(&mut self) {
        self.rotation = None;
    }

    pub(crate) fn interrupt(&mut self) {
        self.choice = None;
        if let Some(p) = self.preparing.as_mut() {
            p.stage = Stage::Cancel;
        }
    }

    pub(crate) fn refused(&mut self) {
        self.choice = None;
        self.rotation = None;
        self.preparing = None;
    }

    pub(super) fn start(
        &mut self,
        v: &View,
        target: Option<(Position, ActorTarget)>,
    ) -> Result<Cmd, &'static str> {
        let command = controls::launch(v, target.map(|t| t.0))?;
        self.choice = None;
        let intent = target.map_or(Intent::Quiver, |(at, who)| Intent::Shoot(at, who));
        self.preparing = Some(Preparation::new(intent, v));
        Ok(command)
    }

    // Even a manual launch or throw can be interrupted before its
    // choices arrive. Never overwrite a quick shot or a page scan.
    pub(super) fn expect_prompt(&mut self, v: &View, command: &Cmd) {
        if self.preparing.is_none()
            && matches!(
                command,
                Cmd::Projectile(Step::Start(_) | Step::Choose(_) | Step::Next | Step::Previous)
            )
        {
            let mut plan = Preparation::new(Intent::Browse, v);
            plan.stage = Stage::Manual;
            self.preparing = Some(plan);
        }
    }

    pub(super) fn manual(&mut self, prompt: Option<&Shot>, step: &Step) {
        if step == &Step::Cancel {
            self.preparing = None;
            self.choice = None;
        } else if matches!(step, Step::Next | Step::Previous) {
            if let Some(plan) = self
                .preparing
                .as_mut()
                .filter(|p| matches!(p.stage, Stage::Picker { .. }))
            {
                let forward = *step == Step::Next;
                plan.pages.turn(forward);
                plan.stage = Stage::Picker { forward };
                // A new, deliberate request may traverse at most one known
                // span of pages, without limiting how often we can browse.
                plan.remaining = plan.pages.last.saturating_add(3);
            }
        } else if let (Step::Choose(i), Some(p)) = (step, prompt) {
            if let Some(&id) = p.items.get(*i) {
                if p.ammunition {
                    self.choice = Some(id);
                }
                if let Some(plan) = self.preparing.as_mut() {
                    if matches!(plan.intent, Intent::Browse) {
                        self.preparing = None;
                    } else {
                        plan.stage = if p.ammunition {
                            Stage::Armed(id)
                        } else {
                            Stage::Scan
                        };
                    }
                }
            }
        }
    }
}

impl Preparation {
    fn new(intent: Intent, v: &View) -> Self {
        Self {
            intent,
            stage: if matches!(intent, Intent::Browse) {
                Stage::Scan
            } else {
                Stage::Launcher
            },
            pages: ChoicePages::default(),
            // Even if every response had just one item, a forward scan and
            // one return trip suffice. Malformed pages cannot loop forever.
            remaining: v.inventory.len().saturating_mul(2).saturating_add(4),
        }
    }

    fn advance(&mut self, v: &View, p: &mut Shot, quiver: Option<ItemTarget>) -> Advance {
        use Advance::*;
        let stale = Abort("The choices changed. Try again.");
        if self.remaining == 0 || matches!(self.stage, Stage::Cancel) {
            return stale;
        }
        self.remaining -= 1;
        if !matches!(self.intent, Intent::Browse) {
            let at = if let Intent::Shoot(at, who) = self.intent {
                if controls::bow_target(v, at) != Some(who) {
                    return Abort("The target moved. Choose again.");
                }
                Some(at)
            } else {
                None
            };
            if let Err(reason) = controls::launch(v, at) {
                return Abort(reason);
            }
        }
        let find = |id| p.items.iter().position(|i| *i == id);
        match self.stage {
            Stage::Launcher if !p.aiming && !p.ammunition => {
                let mut equipped = controls::launchers(v);
                let Some(weapon) = equipped.next() else {
                    return stale;
                };
                if equipped.next().is_some() && !p.items.is_empty() {
                    return Ask;
                }
                if let Some(index) = find(weapon.id) {
                    self.stage = Stage::Scan;
                    Send(Step::Choose(index))
                } else if p.next {
                    Send(Step::Next)
                } else {
                    Abort("You can't shoot with that weapon.")
                }
            }
            Stage::Armed(arrow) if p.aiming && v.inventory.iter().any(|i| i.id == arrow) => {
                let Intent::Shoot(at, _) = self.intent else {
                    return Stow(arrow);
                };
                if p.range.is_some_and(|range| {
                    tor_client_3d_model::chebyshev_distance(v.feet, at) > range.long_cells
                }) {
                    return Abort("Out of range. Move closer to shoot.");
                }
                Aim(at)
            }
            Stage::Scan | Stage::Rewind | Stage::Picker { .. }
                if (p.ammunition || matches!(self.intent, Intent::Browse)) && !p.aiming =>
            {
                self.choices(v, p, quiver)
            }
            _ => stale,
        }
    }

    fn choices(&mut self, v: &View, p: &mut Shot, quiver: Option<ItemTarget>) -> Advance {
        use Advance::*;
        let stale = Abort("The choices changed. Try again.");
        let pages = &mut self.pages;
        if matches!(self.stage, Stage::Scan) {
            if matches!(self.intent, Intent::Shoot(..)) {
                if let Some(i) = p.items.iter().position(|id| Some(*id) == quiver) {
                    return self.arm(v, p, i);
                }
            }
            if !p.items.is_empty() {
                pages.first.get_or_insert(pages.index);
                pages.last = pages.index;
            }
            if p.next {
                return Send(pages.turn(true));
            }
            self.stage = Stage::Rewind;
        }
        let Some(first) = pages.first else {
            return Abort(if p.ammunition {
                "No compatible ammunition for this weapon."
            } else {
                "You have nothing suitable to fire or throw."
            });
        };
        if matches!(self.stage, Stage::Rewind) && pages.index > first {
            return if p.previous {
                Send(pages.turn(false))
            } else {
                stale
            };
        }
        // Never offer an empty page or a navigation button leading nowhere.
        p.previous &= pages.index > first;
        p.next &= pages.index < pages.last;
        if p.items.is_empty() {
            if let Stage::Picker { forward } = self.stage {
                if (forward && p.next) || (!forward && p.previous) {
                    return Send(pages.turn(forward));
                }
            }
            return stale;
        }
        if matches!(self.intent, Intent::Shoot(..)) && first == pages.last && p.items.len() == 1 {
            return self.arm(v, p, 0);
        }
        self.stage = Stage::Picker { forward: true };
        Ask
    }

    fn arm(&mut self, v: &View, p: &Shot, index: usize) -> Advance {
        let id = p.items[index];
        if !v.inventory.iter().any(|i| i.id == id) {
            return Advance::Abort("The choices changed. Try again.");
        }
        self.stage = Stage::Armed(id);
        Advance::Send(Step::Choose(index))
    }
}

impl Game {
    pub fn projectile(&mut self, prompt: Option<Shot>) {
        if self.finished() {
            return;
        }
        // A dismissed request stays in Cancel until Ready lets us close
        // the session's menu. Never display its reply over the new page.
        self.loadout
            .preparing
            .take_if(|plan| matches!(plan.stage, Stage::Manual));
        if self.loadout.preparing.is_none()
            && prompt
                .as_ref()
                .is_some_and(|p| p.next && !p.previous && !p.aiming)
        {
            // Browsing a large pack by hand can encounter the same gaps
            // as quick shots, even on the first throwing or weapon page.
            if let Some(v) = self.view.as_deref() {
                self.loadout.preparing = Some(Preparation::new(Intent::Browse, v));
            }
        }
        if prompt.is_none() {
            self.loadout.preparing = None;
            self.loadout.choice = None;
            if self.page == Page::Projectiles || self.aim == Some(Aim::Shot) {
                self.open(Page::Field);
            }
        } else if self.loadout.preparing.is_none() {
            if prompt.as_ref().is_some_and(|p| p.aiming) {
                if let Some(id) = self.loadout.choice.take().filter(|id| {
                    self.view
                        .as_ref()
                        .is_some_and(|v| v.inventory.iter().any(|i| i.id == *id))
                }) {
                    self.loadout.quiver = Some(id);
                }
                self.open(Page::Field);
                self.aim = Some(Aim::Shot);
            } else {
                self.open(Page::Projectiles);
            }
        }
        self.shot = prompt;
    }

    // Called only after the previous step's prompt and Ready. Intermediate
    // menus stay off screen unless a real decision belongs to the player.
    pub(super) fn continue_archery(&mut self, now: u64) -> Option<Effect> {
        let mut plan = self.loadout.preparing.take()?;
        let mut shot = self.shot.take()?;
        let v = self.view.as_deref()?;
        let shown = v.shown.clone();
        let next = plan.advance(v, &mut shot, self.loadout.quiver);
        self.loadout.choice = None;
        let command = match next {
            Advance::Ask => {
                self.open(Page::Projectiles);
                self.loadout.preparing = Some(plan);
                self.shot = Some(shot);
                return Some(Effect::None);
            }
            Advance::Send(step) => {
                self.loadout.preparing = Some(plan);
                Cmd::Projectile(step)
            }
            Advance::Stow(id) => {
                self.loadout.quiver = Some(id);
                if let Some(item) = v.inventory.iter().find(|i| i.id == id) {
                    self.tell(format!("Quivered {}  ×  {}", item.name, item.quantity), now);
                }
                Cmd::Projectile(Step::Cancel)
            }
            Advance::Aim(at) => {
                if let Stage::Armed(id) = plan.stage {
                    self.loadout.quiver = Some(id);
                }
                if let Some(choices) = controls::aim_targets(v, &Aim::Shot, at, shot.range) {
                    // A cell bearing may hit a different height. Keep the
                    // existing explicit choice when creatures overlap.
                    if !choices.is_empty() {
                        self.page = Page::AimHeight(at);
                        self.aim = Some(Aim::Shot);
                        self.shot = Some(shot);
                        return Some(Effect::None);
                    }
                    self.tell("Choose a visible target in range.", now);
                    Cmd::Projectile(Step::Cancel)
                } else {
                    controls::aim_at(v, &Aim::Shot, at).unwrap_or(Cmd::Projectile(Step::Cancel))
                }
            }
            Advance::Abort(reason) => {
                if !matches!(plan.stage, Stage::Cancel) && self.page == Page::Field {
                    self.tell(reason, now);
                }
                Cmd::Projectile(Step::Cancel)
            }
        };
        self.ready = false;
        Some(Effect::Send(Box::new(Input { shown, command })))
    }

    pub(crate) fn quivering(&self) -> bool {
        self.loadout
            .preparing
            .as_ref()
            .is_some_and(|p| matches!(p.intent, Intent::Quiver))
    }
}

// A normal Wield leaves the designated secondary alone. Only a successful
// deliberate swap rotates it, including the one-weapon stow and redraw.
pub(super) struct Rotation {
    incoming: Option<ItemTarget>,
    outgoing: Option<ItemTarget>,
    picture: u64,
}

pub(crate) fn held_weapons(v: &View) -> impl Iterator<Item = ItemTarget> + '_ {
    v.equipment
        .slots
        .iter()
        .enumerate()
        .filter(|(_, slot)| slot.requires_attack)
        .filter_map(move |(i, _)| v.equipment.occupant(u16::try_from(i).ok()?))
}

impl Game {
    pub(super) fn designate(&mut self, id: ItemTarget, now: u64) -> Effect {
        let Some(v) = self.view.as_deref() else {
            return Effect::None;
        };
        if self.page != Page::Item(id)
            || !v.has_control
            || !v.picture_current
            || !v.inventory.iter().any(|i| {
                i.id == id
                    && i.equipped.is_none()
                    && controls::operations(v, i).contains(&ItemOperation::Wield)
            })
        {
            return Effect::None;
        }
        let choose = self.loadout.secondary != Some(id);
        self.loadout.secondary = choose.then_some(id);
        self.open(Page::Field);
        self.tell(
            if choose {
                "Secondary weapon ready."
            } else {
                "Secondary weapon cleared."
            },
            now,
        );
        Effect::None
    }

    pub(super) fn swap_weapons(&mut self, now: u64) -> Effect {
        let Some(v) = self.view.as_deref() else {
            return Effect::None;
        };
        if !matches!(self.page, Page::Field | Page::Actions)
            || self.aim.is_some()
            || !v.picture_current
            || !v.can_act
            || self.swap.is_some()
            || self.loadout.rotation.is_some()
        {
            return Effect::None;
        }
        let incoming = self.loadout.secondary;
        let (outgoing, action) = if let Some(id) = incoming {
            let Some(slot) = v.equipment.compatible_slots(id).next() else {
                return Effect::None;
            };
            let held = v.equipment.occupant(slot);
            if held == Some(id) {
                self.tell("That weapon is already in hand.", now);
                return Effect::None;
            }
            (held, Action::Use(id, ItemOperation::Wield))
        } else {
            let mut held = held_weapons(v);
            let Some(only) = held.next().filter(|_| held.next().is_none()) else {
                drop(held);
                self.tell("Choose a secondary weapon in your pack.", now);
                return Effect::None;
            };
            (Some(only), Action::Use(only, ItemOperation::Unequip))
        };
        let effect = self.play(action, now);
        if matches!(effect, Effect::Send(_)) {
            self.loadout.rotation = Some(Rotation {
                incoming,
                outgoing,
                picture: self.picture_number,
            });
        }
        effect
    }

    pub(super) fn finish_rotation(&mut self) {
        let Some(change) = self.loadout.rotation.take() else {
            return;
        };
        let Some(v) = self.view.as_deref() else {
            return;
        };
        if self.picture_number <= change.picture
            || !v.picture_current
            || !v.has_control
            || v.hud.finished()
            || !v.can_act
            || v.identify.is_some()
        {
            return;
        }
        let equipped = |id| held_weapons(v).any(|i| i == id);
        if change.incoming.is_none_or(equipped) && change.outgoing.is_none_or(|id| !equipped(id)) {
            self.loadout.secondary = change
                .outgoing
                .filter(|id| v.inventory.iter().any(|i| i.id == *id));
        }
    }
}
