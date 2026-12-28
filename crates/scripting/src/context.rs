//! The `ctx` object handlers receive: scoped queries and effect requests.

use crate::values::{self, id};
use crate::{Meter, Program, RuntimeConfig, EFFECT_COST, QUERY_COST};
use mlua::{Function, Lua, MultiValue, Table, Value as LuaValue};
use std::cell::RefCell;
use tor_simulation::planes::ReturnPolicy;
use tor_simulation::scripting::{
    script_random, ActorClass, Audience, Binding, BindingId, FilterKey, HookFact, HookKind,
    HookOutput, MessageSegment, MessageStyle, Owner, RunEnd, ScriptEffect, ScriptView, TimerId,
    Value, VarScope, MAX_EFFECTS_PER_CALL, MAX_MESSAGE_SEGMENTS,
};
use tor_simulation::{ItemId, ItemIdentity};

pub(crate) struct Call<'a> {
    pub view: ScriptView<'a>,
    pub facts: &'a [HookFact],
    pub program: &'a Program,
    pub config: &'a RuntimeConfig,
    pub meter: &'a Meter,
}

struct CallState {
    effects: Vec<ScriptEffect>,
    rng: u64,
    next_binding: u64,
    next_timer: u64,
    /// The next item identity in each region this call placed an item in.
    next_items: std::collections::BTreeMap<tor_world::RegionId, u64>,
}

fn arg(args: &MultiValue, index: usize) -> LuaValue {
    // Index 0 is `ctx` itself for method calls.
    args.get(index + 1).cloned().unwrap_or(LuaValue::Nil)
}

fn budget_error() -> mlua::Error {
    mlua::Error::runtime("work budget exhausted")
}

fn owner(value: &LuaValue) -> mlua::Result<Option<Owner>> {
    match value {
        LuaValue::Nil => Ok(None),
        LuaValue::String(text) => {
            let text = text.to_str()?.to_owned();
            if text.starts_with("actor:") {
                Ok(Some(Owner::Actor(values::actor(value)?)))
            } else if text.starts_with("item:") {
                Ok(Some(Owner::Item(values::item(value)?)))
            } else if text.starts_with("region:") {
                Ok(Some(Owner::Region(values::region(value)?)))
            } else {
                Err(mlua::Error::runtime(
                    "owner must be an actor, item or region id",
                ))
            }
        }
        _ => Err(mlua::Error::runtime(
            "owner must be an actor, item or region id",
        )),
    }
}

fn scope(value: &LuaValue) -> mlua::Result<VarScope> {
    Ok(match owner(value)? {
        None => VarScope::Scenario,
        Some(Owner::Actor(actor)) => VarScope::Actor(actor),
        Some(Owner::Item(item)) => VarScope::Item(item),
        Some(Owner::Region(region)) => VarScope::Region(region),
    })
}

fn to_lua(lua: &Lua, value: &Value) -> mlua::Result<LuaValue> {
    Ok(match value {
        Value::Bool(b) => LuaValue::Boolean(*b),
        Value::Int(n) => {
            if n.unsigned_abs() >= values::EXACT_INTEGER {
                return Err(mlua::Error::runtime("stored integer exceeds 2^53"));
            }
            LuaValue::Number(*n as f64)
        }
        Value::Text(text) => LuaValue::String(lua.create_string(text)?),
    })
}

fn from_lua(value: &LuaValue) -> mlua::Result<Value> {
    Ok(match value {
        LuaValue::Boolean(b) => Value::Bool(*b),
        LuaValue::Integer(_) | LuaValue::Number(_) => Value::Int(values::integer(value, "value")?),
        LuaValue::String(_) => Value::Text(values::text(value, "value")?),
        _ => {
            return Err(mlua::Error::runtime(
                "variables hold booleans, numbers or strings",
            ))
        }
    })
}

/// Split `{control:id}` placeholders out of message text.
fn segments(
    text: &str,
    controls: &std::collections::BTreeSet<String>,
) -> mlua::Result<Vec<MessageSegment>> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("{control:") {
        if start > 0 {
            out.push(MessageSegment::Text(rest[..start].to_owned()));
        }
        let after = &rest[start + "{control:".len()..];
        let end = after
            .find('}')
            .ok_or_else(|| mlua::Error::runtime("unterminated {control:...} placeholder"))?;
        let control = &after[..end];
        if !controls.contains(control) {
            return Err(mlua::Error::runtime(format!("unknown control {control}")));
        }
        out.push(MessageSegment::Control(control.to_owned()));
        rest = &after[end + 1..];
    }
    if !rest.is_empty() {
        out.push(MessageSegment::Text(rest.to_owned()));
    }
    if out.len() > MAX_MESSAGE_SEGMENTS {
        return Err(mlua::Error::runtime("a message needs 1 to 32 segments"));
    }
    if !tor_simulation::scripting::valid_message(&out) {
        return Err(mlua::Error::runtime(
            "a message needs visible text or a control and no control characters",
        ));
    }
    Ok(out)
}

fn optional_actor(value: &LuaValue) -> mlua::Result<Option<tor_simulation::ActorId>> {
    match value {
        LuaValue::Nil => Ok(None),
        value => values::actor(value).map(Some),
    }
}

fn array(lua: &Lua, items: impl IntoIterator<Item = String>) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    for (index, item) in items.into_iter().enumerate() {
        table.raw_set(index + 1, item)?;
    }
    Ok(table)
}

/// Register one scoped `ctx` method; its closure copies the bindings reference.
macro_rules! method {
    ($ctx:ident, $scope:ident, $name:literal, |$lua:ident, $args:ident| $body:expr) => {
        $ctx.set(
            $name,
            $scope.create_function(move |$lua, $args: MultiValue| $body)?,
        )?;
    };
}

/// Borrowed inputs shared by every `ctx` method of one hook call.
struct Bindings<'a> {
    view: ScriptView<'a>,
    meter: &'a Meter,
    program: &'a Program,
    config: &'a RuntimeConfig,
    calls: &'a RefCell<CallState>,
}

impl Bindings<'_> {
    /// Charge one query against the call budget.
    fn query(&self) -> mlua::Result<()> {
        if self.meter.charge(QUERY_COST) {
            Ok(())
        } else {
            Err(budget_error())
        }
    }

    /// Charge and record one effect, within the per-call effect limit.
    fn effect(&self, effect: ScriptEffect) -> mlua::Result<()> {
        if !self.meter.charge(EFFECT_COST) {
            return Err(budget_error());
        }
        let mut calls = self.calls.borrow_mut();
        if calls.effects.len() >= MAX_EFFECTS_PER_CALL {
            return Err(mlua::Error::runtime("too many effects in one call"));
        }
        calls.effects.push(effect);
        Ok(())
    }
}

/// Read-only `ctx` queries over the disclosed script view.
fn register_queries<'scope>(
    scope: &'scope mlua::Scope<'scope, '_>,
    ctx: &Table,
    b: &'scope Bindings<'_>,
) -> mlua::Result<()> {
    method!(ctx, scope, "tick", |lua, _a| {
        b.query()?;
        values::exact(lua, b.view.tick())
    });
    method!(ctx, scope, "anchor", |lua, a| {
        b.query()?;
        let name = values::text(&arg(&a, 0), "anchor")?;
        let at = b
            .config
            .anchors
            .get(&name)
            .ok_or_else(|| mlua::Error::runtime(format!("unknown anchor {name}")))?;
        values::cell(lua, *at)
    });
    method!(ctx, scope, "location", |lua, a| {
        b.query()?;
        match b.view.actor_location(values::actor(&arg(&a, 0))?) {
            Some(at) => Ok(LuaValue::Table(values::cell(lua, at)?)),
            None => Ok(LuaValue::Nil),
        }
    });
    method!(ctx, scope, "plane", |_lua, a| {
        b.query()?;
        Ok(b.view
            .actor_plane(values::actor(&arg(&a, 0))?)
            .map(str::to_owned))
    });
    method!(ctx, scope, "knows_plane", |_lua, a| {
        b.query()?;
        let actor = values::actor(&arg(&a, 0))?;
        let plane = values::text(&arg(&a, 1), "plane")?;
        Ok(b.view.knows_plane(actor, &plane))
    });
    method!(ctx, scope, "check", |_lua, a| {
        b.query()?;
        let actor = values::actor(&arg(&a, 0))?;
        let name = values::text(&arg(&a, 1), "skill")?;
        let skill = tor_simulation::attributes::Skill::ALL
            .into_iter()
            .find(|skill| skill.as_str() == name)
            .ok_or_else(|| mlua::Error::runtime("unknown skill"))?;
        let dc = i32::try_from(values::integer(&arg(&a, 2), "difficulty")?)
            .map_err(|_| mlua::Error::runtime("difficulty out of range"))?;
        let mut calls = b.calls.borrow_mut();
        b.view
            .check(actor, skill, dc, &mut calls.rng)
            .ok_or_else(|| mlua::Error::runtime("that actor cannot make checks"))
    });
    method!(ctx, scope, "alive", |_lua, a| {
        b.query()?;
        Ok(b.view.alive(values::actor(&arg(&a, 0))?))
    });
    method!(ctx, scope, "is_character", |_lua, a| {
        b.query()?;
        Ok(b.view.is_character(values::actor(&arg(&a, 0))?))
    });
    method!(ctx, scope, "characters", |lua, _a| {
        b.query()?;
        array(lua, b.view.characters().map(|actor| id("actor", actor.0)))
    });
    method!(ctx, scope, "selected", |_lua, _a| {
        b.query()?;
        Ok(b.view.selected().map(|actor| id("actor", actor.0)))
    });
    method!(ctx, scope, "faction", |_lua, a| {
        b.query()?;
        Ok(b.view
            .faction(values::actor(&arg(&a, 0))?)
            .map(str::to_owned))
    });
    method!(ctx, scope, "actors_at", |lua, a| {
        b.query()?;
        let at = values::parse_cell(&arg(&a, 0))?;
        array(
            lua,
            b.view
                .actors_at(at)
                .into_iter()
                .map(|actor| id("actor", actor.0)),
        )
    });
    method!(ctx, scope, "health", |lua, a| {
        b.query()?;
        match b.view.health(values::actor(&arg(&a, 0))?) {
            Some((current, max)) => Ok(MultiValue::from_vec(vec![
                values::exact(lua, current)?,
                values::exact(lua, max)?,
            ])),
            None => Ok(MultiValue::new()),
        }
    });
    method!(ctx, scope, "engagement", |lua, a| {
        b.query()?;
        match b.view.engagement(values::actor(&arg(&a, 0))?) {
            Some((target, at)) => {
                let table = lua.create_table()?;
                table.set("target", id("actor", target.0))?;
                table.set("at", values::cell(lua, at)?)?;
                table.set_readonly(true);
                Ok(LuaValue::Table(table))
            }
            None => Ok(LuaValue::Nil),
        }
    });
    method!(ctx, scope, "ai_state", |_lua, a| {
        b.query()?;
        Ok(b.view
            .ai_state(values::actor(&arg(&a, 0))?)
            .map(|state| match state {
                tor_simulation::ai::State::Search => "search",
                tor_simulation::ai::State::Attack => "attack",
                tor_simulation::ai::State::Flee => "flee",
            }))
    });
    method!(ctx, scope, "pack", |lua, a| {
        b.query()?;
        match b.view.pack(values::actor(&arg(&a, 0))?) {
            Some(pack) => values::exact(lua, u64::from(pack)),
            None => Ok(LuaValue::Nil),
        }
    });
    method!(ctx, scope, "carried", |lua, a| {
        b.query()?;
        let actor = values::actor(&arg(&a, 0))?;
        array(
            lua,
            b.view
                .carried(actor)
                .into_iter()
                .map(|item| id("item", item.0)),
        )
    });
    method!(ctx, scope, "items_at", |lua, a| {
        b.query()?;
        let at = values::parse_cell(&arg(&a, 0))?;
        array(
            lua,
            b.view
                .items_at(at)
                .into_iter()
                .map(|item| id("item", item.0)),
        )
    });
    method!(ctx, scope, "item_identity", |_lua, a| {
        b.query()?;
        Ok(b.view
            .item_identity(values::item(&arg(&a, 0))?)
            .map(|identity| identity.as_str().to_owned()))
    });
    method!(ctx, scope, "door_open", |_lua, a| {
        b.query()?;
        Ok(b.view.door_open(values::parse_cell(&arg(&a, 0))?))
    });
    method!(ctx, scope, "var", |lua, a| {
        b.query()?;
        let name = values::text(&arg(&a, 0), "variable")?;
        match b.view.var(scope_arg(&a, 1)?, &name) {
            Some(value) => to_lua(lua, value),
            None => Ok(LuaValue::Nil),
        }
    });
    method!(ctx, scope, "timer_remaining", |lua, a| {
        b.query()?;
        match b.view.timer_remaining(values::timer(&arg(&a, 0))?) {
            Some(left) => values::exact(lua, left),
            None => Ok(LuaValue::Nil),
        }
    });
    method!(ctx, scope, "random", |_lua, a| {
        b.query()?;
        let bound = values::count(&arg(&a, 0), "random bound")?;
        let mut calls = b.calls.borrow_mut();
        let draw = script_random(&mut calls.rng, bound)
            .ok_or_else(|| mlua::Error::runtime("random bound must be at least 1"))?;
        Ok((draw + 1) as f64)
    });
    Ok(())
}

/// `ctx` effects, recorded for the host to apply after the hook returns.
fn register_effects<'scope>(
    scope: &'scope mlua::Scope<'scope, '_>,
    ctx: &Table,
    b: &'scope Bindings<'_>,
) -> mlua::Result<()> {
    method!(ctx, scope, "message", |_lua, a| {
        let text = values::text(&arg(&a, 0), "message")?;
        let options = arg(&a, 1);
        let (style, audience) = match &options {
            LuaValue::Nil => (MessageStyle::Tutorial, Audience::Characters),
            LuaValue::Table(options) => {
                let style = match options.get::<LuaValue>("style")? {
                    LuaValue::Nil => MessageStyle::Tutorial,
                    value => match values::text(&value, "style")?.as_str() {
                        "tutorial" => MessageStyle::Tutorial,
                        "hint" => MessageStyle::Hint,
                        "narration" => MessageStyle::Narration,
                        other => {
                            return Err(mlua::Error::runtime(format!("unknown style {other}")))
                        }
                    },
                };
                let audience = match options.get::<LuaValue>("to")? {
                    LuaValue::Nil => Audience::Characters,
                    value => Audience::Actor(values::actor(&value)?),
                };
                (style, audience)
            }
            _ => return Err(mlua::Error::runtime("message options must be a table")),
        };
        b.effect(ScriptEffect::Message {
            audience,
            style,
            segments: segments(&text, &b.config.controls)?,
        })
    });
    method!(ctx, scope, "set_var", |_lua, a| {
        b.effect(ScriptEffect::SetVar {
            name: values::text(&arg(&a, 0), "variable")?,
            value: from_lua(&arg(&a, 1))?,
            scope: scope_arg(&a, 2)?,
        })
    });
    method!(ctx, scope, "clear_var", |_lua, a| {
        b.effect(ScriptEffect::ClearVar {
            name: values::text(&arg(&a, 0), "variable")?,
            scope: scope_arg(&a, 1)?,
        })
    });
    method!(ctx, scope, "start_timer", |_lua, a| {
        let name = values::text(&arg(&a, 0), "handler")?;
        let handler = b
            .program
            .handler_id(&name)
            .ok_or_else(|| mlua::Error::runtime(format!("unknown handler {name}")))?;
        let after = values::count(&arg(&a, 1), "timer delay")?;
        let (arg_value, timer_owner) = match arg(&a, 2) {
            LuaValue::Nil => (0, None),
            LuaValue::Table(options) => (
                match options.get::<LuaValue>("arg")? {
                    LuaValue::Nil => 0,
                    value => values::integer(&value, "timer arg")?,
                },
                owner(&options.get::<LuaValue>("owner")?)?,
            ),
            _ => return Err(mlua::Error::runtime("timer options must be a table")),
        };
        let timer = {
            let mut calls = b.calls.borrow_mut();
            let timer = TimerId(calls.next_timer);
            calls.next_timer += 1;
            timer
        };
        b.effect(ScriptEffect::StartTimer {
            id: timer,
            handler,
            owner: timer_owner,
            after,
            arg: arg_value,
        })?;
        Ok(id("timer", timer.0))
    });
    method!(ctx, scope, "cancel_timer", |_lua, a| {
        b.effect(ScriptEffect::CancelTimer {
            id: values::timer(&arg(&a, 0))?,
        })
    });
    method!(ctx, scope, "bind", |_lua, a| {
        let LuaValue::Table(spec) = arg(&a, 0) else {
            return Err(mlua::Error::runtime("bind takes a table"));
        };
        let binding = parse_binding(&spec, b.program)?;
        let binding_id = {
            let mut calls = b.calls.borrow_mut();
            let next = BindingId(calls.next_binding);
            calls.next_binding += 1;
            next
        };
        b.effect(ScriptEffect::Bind {
            id: binding_id,
            binding,
        })?;
        Ok(id("binding", binding_id.0))
    });
    method!(ctx, scope, "unbind", |_lua, a| {
        b.effect(ScriptEffect::Unbind {
            id: values::binding(&arg(&a, 0))?,
        })
    });
    method!(ctx, scope, "set_door", |_lua, a| {
        let open = match arg(&a, 1) {
            LuaValue::Boolean(open) => open,
            _ => return Err(mlua::Error::runtime("set_door needs true or false")),
        };
        b.effect(ScriptEffect::SetDoor {
            at: values::parse_cell(&arg(&a, 0))?,
            open,
        })
    });
    method!(ctx, scope, "place_item", |_lua, a| {
        let identity: ItemIdentity = values::text(&arg(&a, 0), "item identity")?
            .parse()
            .map_err(|_| mlua::Error::runtime("invalid item identity"))?;
        let name = values::text(&arg(&a, 1), "item name")?;
        let at = values::parse_cell(&arg(&a, 2))?;
        let item = {
            let mut calls = b.calls.borrow_mut();
            let next = match calls.next_items.get(&at.region) {
                Some(next) => *next,
                None => {
                    b.view
                        .next_item(at.region)
                        .ok_or_else(|| mlua::Error::runtime("item identities are exhausted"))?
                        .0
                }
            };
            calls.next_items.insert(at.region, next + 1);
            ItemId(next)
        };
        b.effect(ScriptEffect::PlaceItem {
            id: item,
            identity,
            name,
            at,
        })?;
        Ok(id("item", item.0))
    });
    method!(ctx, scope, "remove_item", |_lua, a| {
        b.effect(ScriptEffect::RemoveItem {
            item: values::item(&arg(&a, 0))?,
        })
    });
    method!(ctx, scope, "shift", |_lua, a| {
        let actor = values::actor(&arg(&a, 0))?;
        let plane = values::text(&arg(&a, 1), "plane")?;
        if !b.view.plane_known(&plane) {
            return Err(mlua::Error::runtime("unknown plane"));
        }
        let (returns, duration, reveals) = match arg(&a, 2) {
            LuaValue::Nil => (ReturnPolicy::Action, None, false),
            LuaValue::Table(options) => {
                let returns = match options.get::<LuaValue>("returns")? {
                    LuaValue::Nil => ReturnPolicy::Action,
                    value => match values::text(&value, "returns")?.as_str() {
                        "action" => ReturnPolicy::Action,
                        "expiry_only" => ReturnPolicy::ExpiryOnly,
                        "none" => ReturnPolicy::None,
                        _ => return Err(mlua::Error::runtime("unknown return policy")),
                    },
                };
                let duration = match options.get::<LuaValue>("duration")? {
                    LuaValue::Nil => None,
                    value => Some(
                        u64::try_from(values::integer(&value, "duration")?)
                            .ok()
                            .and_then(std::num::NonZeroU64::new)
                            .ok_or_else(|| mlua::Error::runtime("duration must be positive"))?,
                    ),
                };
                let reveals = match options.get::<LuaValue>("reveals")? {
                    LuaValue::Nil => false,
                    LuaValue::Boolean(reveals) => reveals,
                    _ => return Err(mlua::Error::runtime("reveals must be a boolean")),
                };
                (returns, duration, reveals)
            }
            _ => return Err(mlua::Error::runtime("shift options must be a table")),
        };
        b.effect(ScriptEffect::ShiftPlane {
            actor,
            plane,
            returns,
            duration,
            reveals,
        })
    });
    method!(ctx, scope, "open_channel", |_lua, a| {
        b.effect(ScriptEffect::OpenGlimpse {
            observer: values::actor(&arg(&a, 0))?,
            target: values::actor(&arg(&a, 1))?,
        })
    });
    method!(ctx, scope, "reveal_plane", |_lua, a| {
        let actor = values::actor(&arg(&a, 0))?;
        let plane = values::text(&arg(&a, 1), "plane")?;
        if !b.view.plane_known(&plane) {
            return Err(mlua::Error::runtime("unknown plane"));
        }
        b.effect(ScriptEffect::RevealPlane { actor, plane })
    });
    method!(ctx, scope, "teleport", |_lua, a| {
        b.effect(ScriptEffect::Teleport {
            actor: values::actor(&arg(&a, 0))?,
            to: values::parse_cell(&arg(&a, 1))?,
        })
    });
    method!(ctx, scope, "alert", |_lua, a| {
        b.effect(ScriptEffect::Alert {
            actor: values::actor(&arg(&a, 0))?,
            at: values::parse_cell(&arg(&a, 1))?,
        })
    });
    method!(ctx, scope, "engage", |_lua, a| {
        b.effect(ScriptEffect::Engage {
            actor: values::actor(&arg(&a, 0))?,
            target: values::actor(&arg(&a, 1))?,
        })
    });
    method!(ctx, scope, "calm", |_lua, a| {
        b.effect(ScriptEffect::Calm {
            actor: values::actor(&arg(&a, 0))?,
        })
    });
    method!(ctx, scope, "frighten", |_lua, a| {
        let actor = values::actor(&arg(&a, 0))?;
        let ticks = u64::try_from(values::integer(&arg(&a, 1), "duration")?)
            .ok()
            .and_then(std::num::NonZeroU64::new)
            .filter(|ticks| ticks.get() <= tor_simulation::behavior::MAX_FRIGHT_TICKS)
            .ok_or_else(|| {
                mlua::Error::runtime(format!(
                    "duration must be 1 to {}",
                    tor_simulation::behavior::MAX_FRIGHT_TICKS
                ))
            })?;
        let from = match arg(&a, 2) {
            LuaValue::Nil => None,
            LuaValue::Table(options) => match options.get::<LuaValue>("from")? {
                LuaValue::Nil => None,
                value => Some(values::parse_cell(&value)?),
            },
            _ => return Err(mlua::Error::runtime("frighten options must be a table")),
        };
        b.effect(ScriptEffect::Frighten { actor, ticks, from })
    });
    method!(ctx, scope, "set_profile", |_lua, a| {
        let actor = values::actor(&arg(&a, 0))?;
        let profile = values::text(&arg(&a, 1), "profile")?;
        if !b.view.ai_profile_known(&profile) {
            return Err(mlua::Error::runtime(format!(
                "unknown AI profile {profile}"
            )));
        }
        b.effect(ScriptEffect::SetAiProfile { actor, profile })
    });
    method!(ctx, scope, "set_home", |_lua, a| {
        b.effect(ScriptEffect::SetHome {
            actor: values::actor(&arg(&a, 0))?,
            at: values::parse_cell(&arg(&a, 1))?,
        })
    });
    method!(ctx, scope, "set_patrol", |_lua, a| {
        let actor = values::actor(&arg(&a, 0))?;
        let points = match arg(&a, 1) {
            LuaValue::Nil => Vec::new(),
            LuaValue::Table(cells) => cells
                .sequence_values::<LuaValue>()
                .map(|cell| values::parse_cell(&cell?))
                .collect::<mlua::Result<Vec<_>>>()?,
            _ => return Err(mlua::Error::runtime("a patrol is a list of cells")),
        };
        if points.len() > tor_simulation::behavior::MAX_PATROL_POINTS {
            return Err(mlua::Error::runtime(format!(
                "a patrol has at most {} points",
                tor_simulation::behavior::MAX_PATROL_POINTS
            )));
        }
        b.effect(ScriptEffect::SetPatrol { actor, points })
    });
    method!(ctx, scope, "set_pack", |_lua, a| {
        let actor = values::actor(&arg(&a, 0))?;
        let pack = match arg(&a, 1) {
            LuaValue::Nil => None,
            value => Some(
                u32::try_from(values::count(&value, "pack")?)
                    .map_err(|_| mlua::Error::runtime("a pack is a number from 0 to 4294967295"))?,
            ),
        };
        b.effect(ScriptEffect::SetPack { actor, pack })
    });
    method!(ctx, scope, "win", |_lua, a| {
        let actor = optional_actor(&arg(&a, 0))?;
        let continuing = match arg(&a, 1) {
            LuaValue::Nil => false,
            LuaValue::Table(options) => match options.get::<LuaValue>("continue")? {
                LuaValue::Nil => false,
                LuaValue::Boolean(continuing) => continuing,
                _ => return Err(mlua::Error::runtime("continue must be a boolean")),
            },
            _ => return Err(mlua::Error::runtime("win options must be a table")),
        };
        b.effect(ScriptEffect::EndRun {
            end: RunEnd::Victory,
            actor,
            terminal: !continuing,
        })
    });
    method!(ctx, scope, "lose", |_lua, a| {
        b.effect(ScriptEffect::EndRun {
            end: RunEnd::Defeat,
            actor: optional_actor(&arg(&a, 0))?,
            terminal: true,
        })
    });
    method!(ctx, scope, "end_arena", |_lua, a| {
        let winner = match arg(&a, 0) {
            LuaValue::Nil => None,
            value => Some(values::text(&value, "winner")?),
        };
        b.effect(ScriptEffect::StopArena { winner })
    });
    method!(ctx, scope, "set_goal", |_lua, a| {
        let text = values::text(&arg(&a, 0), "goal")?;
        let (audience, cell) = match arg(&a, 1) {
            LuaValue::Nil => (Audience::Characters, None),
            LuaValue::Table(options) => {
                let audience = match options.get::<LuaValue>("to")? {
                    LuaValue::Nil => Audience::Characters,
                    value => Audience::Actor(values::actor(&value)?),
                };
                let cell = match options.get::<LuaValue>("cell")? {
                    LuaValue::Nil => None,
                    value => Some(values::parse_cell(&value)?),
                };
                (audience, cell)
            }
            _ => return Err(mlua::Error::runtime("goal options must be a table")),
        };
        b.effect(ScriptEffect::SetGoal {
            audience,
            segments: segments(&text, &b.config.controls)?,
            cell,
        })
    });
    method!(ctx, scope, "clear_goal", |_lua, a| {
        let audience = match arg(&a, 0) {
            LuaValue::Nil => Audience::Characters,
            LuaValue::Table(options) => match options.get::<LuaValue>("to")? {
                LuaValue::Nil => Audience::Characters,
                value => Audience::Actor(values::actor(&value)?),
            },
            _ => return Err(mlua::Error::runtime("clear_goal options must be a table")),
        };
        b.effect(ScriptEffect::ClearGoal { audience })
    });
    method!(ctx, scope, "set_face_override", |_lua, a| {
        let location = values::parse_cell(&arg(&a, 0))?;
        let face_str = values::text(&arg(&a, 1), "face")?;
        let face = crate::dress::parse_face_dir(&face_str)
            .ok_or_else(|| mlua::Error::runtime("face must be -x, +x, -y, +y, -z, or +z"))?;
        let override_ = match arg(&a, 2) {
            LuaValue::Nil => None,
            LuaValue::Table(tbl) => Some(crate::dress::parse_face_override_table(&tbl)?),
            _ => return Err(mlua::Error::runtime("face override must be a table or nil")),
        };
        b.effect(ScriptEffect::SetFaceOverride {
            location,
            face,
            override_,
        })
    });
    method!(ctx, scope, "clear_face_override", |_lua, a| {
        let location = values::parse_cell(&arg(&a, 0))?;
        let face_str = values::text(&arg(&a, 1), "face")?;
        let face = crate::dress::parse_face_dir(&face_str)
            .ok_or_else(|| mlua::Error::runtime("face must be -x, +x, -y, +y, -z, or +z"))?;
        b.effect(ScriptEffect::SetFaceOverride {
            location,
            face,
            override_: None,
        })
    });
    method!(ctx, scope, "set_region_style", |_lua, a| {
        let region = values::region(&arg(&a, 0))?;
        let LuaValue::Table(style_tbl) = arg(&a, 1) else {
            return Err(mlua::Error::runtime("style must be a table"));
        };
        let style = crate::dress::parse_region_style_table(&style_tbl)?;
        let (area_id, min, max) = match arg(&a, 2) {
            LuaValue::Nil => (None, None, None),
            LuaValue::Table(opts) => {
                let area_id = opts.get::<Option<String>>("area")?;
                let min = opts
                    .get::<Option<Table>>("min")?
                    .map(|t| crate::dress::parse_vec3_i32(&t))
                    .transpose()?;
                let max = opts
                    .get::<Option<Table>>("max")?
                    .map(|t| crate::dress::parse_vec3_i32(&t))
                    .transpose()?;
                (area_id, min, max)
            }
            _ => {
                return Err(mlua::Error::runtime(
                    "set_region_style options must be a table",
                ))
            }
        };
        b.effect(ScriptEffect::SetRegionStyle {
            region,
            area_id,
            min,
            max,
            style: Box::new(style),
        })
    });
    Ok(())
}

pub(crate) fn invoke(
    lua: &Lua,
    chunk: &Function,
    function: &str,
    call: Call<'_>,
) -> mlua::Result<HookOutput> {
    lua.gc_collect()?;
    let state = call.view.state();
    let calls = RefCell::new(CallState {
        effects: Vec::new(),
        rng: state.rng(),
        next_binding: state.next_binding().0,
        next_timer: state.next_timer().0,
        next_items: Default::default(),
    });
    let bindings = Bindings {
        view: call.view,
        meter: call.meter,
        program: call.program,
        config: call.config,
        calls: &calls,
    };
    lua.scope(|scope| {
        let ctx = lua.create_table()?;
        register_queries(scope, &ctx, &bindings)?;
        register_effects(scope, &ctx, &bindings)?;
        ctx.set_readonly(true);

        let facts = lua.create_table()?;
        for (index, fact) in call.facts.iter().enumerate() {
            facts.raw_set(index + 1, values::fact(lua, fact)?)?;
        }
        facts.set_readonly(true);
        chunk.set_environment(crate::fresh_env(lua)?)?;
        let module: Table = chunk.call(())?;
        let handler: Function = module.get(function)?;
        handler.call::<()>((ctx, facts))?;
        Ok(())
    })?;
    let calls = calls.into_inner();
    Ok(HookOutput {
        effects: calls.effects,
        rng: calls.rng,
    })
}

fn scope_arg(args: &MultiValue, index: usize) -> mlua::Result<VarScope> {
    scope(&arg(args, index))
}

fn parse_binding(spec: &Table, program: &Program) -> mlua::Result<Binding> {
    let on = values::text(&spec.get::<LuaValue>("on")?, "on")?;
    let kind = HookKind::from_id(&on)
        .filter(|kind| *kind != HookKind::Timer)
        .ok_or_else(|| mlua::Error::runtime(format!("unknown hook {on}")))?;
    let name = values::text(&spec.get::<LuaValue>("handler")?, "handler")?;
    let handler = program
        .handler_id(&name)
        .ok_or_else(|| mlua::Error::runtime(format!("unknown handler {name}")))?;
    let mut keys = Vec::new();
    if let value @ LuaValue::Table(_) = spec.get::<LuaValue>("cell")? {
        keys.push(FilterKey::Cell(values::parse_cell(&value)?));
    }
    for (field, parse) in [
        (
            "region",
            (|v: &LuaValue| values::region(v).map(FilterKey::Region))
                as fn(&LuaValue) -> mlua::Result<FilterKey>,
        ),
        ("actor", |v| values::actor(v).map(FilterKey::Actor)),
        ("item", |v| values::item(v).map(FilterKey::Item)),
    ] {
        let value = spec.get::<LuaValue>(field)?;
        if !value.is_nil() {
            keys.push(parse(&value)?);
        }
    }
    if let value @ LuaValue::String(_) = spec.get::<LuaValue>("identity")? {
        keys.push(FilterKey::ItemIdentity(
            values::text(&value, "identity")?
                .parse()
                .map_err(|_| mlua::Error::runtime("invalid item identity"))?,
        ));
    }
    if keys.len() > 1 {
        return Err(mlua::Error::runtime("a binding takes at most one filter"));
    }
    let key = keys.pop().unwrap_or(FilterKey::Any);
    if !kind.accepts(&key) {
        return Err(mlua::Error::runtime(format!(
            "{on} cannot be filtered that way"
        )));
    }
    let actors = match spec.get::<LuaValue>("actors")? {
        LuaValue::Nil => ActorClass::Character,
        value => match values::text(&value, "actors")?.as_str() {
            "character" => ActorClass::Character,
            "creature" => ActorClass::Creature,
            "any" => ActorClass::Any,
            other => return Err(mlua::Error::runtime(format!("unknown actor class {other}"))),
        },
    };
    let once = match spec.get::<LuaValue>("once")? {
        LuaValue::Nil => false,
        LuaValue::Boolean(once) => once,
        _ => return Err(mlua::Error::runtime("once must be a boolean")),
    };
    Ok(Binding {
        kind,
        key,
        actors,
        handler,
        owner: owner(&spec.get::<LuaValue>("owner")?)?,
        once,
    })
}
