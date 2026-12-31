use super::*;
mod training;
use crate::{cast, controls};
use tor_client_3d_model::{Intent, ProjectileStep, View};
use tor_client_common::items::ItemOperation;
use tor_protocol::Injury;

mod filters;
mod guide;
#[cfg(test)]
mod guide_tests;
mod notebook;
mod planes;
mod stairs;
mod survival;
#[cfg(test)]
mod survival_tests;

struct Row {
    art: Option<Tile>,
    name: String,
    detail: String,
    action: Option<Action>,
}
struct Sheet {
    name: String,
    art: Option<Tile>,
    rows: Vec<Row>,
    archive: Option<notebook::Archive>,
}
impl Sheet {
    fn new(name: impl Into<String>, icon: Icon) -> Self {
        Self {
            name: name.into(),
            art: Some(icons::icon(icon)),
            rows: Vec::new(),
            archive: None,
        }
    }
    fn prose(&mut self, text: impl Into<String>) {
        let name = text.into();
        if !name.trim().is_empty() {
            self.rows.push(Row {
                art: None,
                name,
                detail: String::new(),
                action: None,
            })
        }
    }
    fn row(
        &mut self,
        art: Tile,
        name: impl Into<String>,
        detail: impl Into<String>,
        action: Action,
    ) {
        self.rows.push(Row {
            art: Some(art),
            name: name.into(),
            detail: detail.into(),
            action: Some(action),
        })
    }
    fn option(&mut self, ic: Icon, label: impl Into<String>, a: Action) {
        self.row(icons::icon(ic), label, "", a)
    }
}
fn quantity(name: &str, n: u64) -> String {
    if n > 1 {
        format!("{}   × {n}", capital(name))
    } else {
        capital(name)
    }
}

fn offsets(from: Position, to: Position) -> Vec<String> {
    let mut detail = Vec::new();
    if to.x != from.x {
        let dir = if to.x < from.x { "west" } else { "east" };
        detail.push(format!("{} {dir}", to.x.abs_diff(from.x)));
    }
    if to.y != from.y {
        let dir = if to.y < from.y { "north" } else { "south" };
        detail.push(format!("{} {dir}", to.y.abs_diff(from.y)));
    }
    detail
}

fn journal(g: &Game, v: &View) -> Sheet {
    let mut s = Sheet::new("Journal", Icon::Journal);
    if let Some(goal) = &v.hud.goal {
        s.prose(hints::for_player(goal, g.touch))
    }
    if let Some(at) = v.hud.goal_position {
        let mut detail = vec!["Violet star".to_owned()];
        if at == v.feet {
            detail.push("You are here".into());
        }
        detail.extend(offsets(v.feet, at));
        s.row(
            icons::icon(Icon::Star),
            "Goal location",
            detail.join("  ·  "),
            Action::Open(Page::Inspect(at)),
        );
    }
    if let Some(area) = tor_client_common::atmosphere::describe_area_look(
        v.atmosphere.as_ref(),
        &v.visible,
        |c, f| v.face_atmosphere(c, f),
    ) {
        s.prose(area);
    }
    s.option(Icon::Map, "Explored territory", Action::Open(Page::Map));
    if v.has_planes {
        s.row(
            icons::icon(Icon::Eye),
            "Plane sight",
            v.hud.plane_description.as_deref().unwrap_or_default(),
            Action::Open(Page::PlaneSight),
        );
    }
    for &kind in &v.chart_kinds {
        s.option(
            Icon::Eye,
            tor_client_common::charts::kind_label(kind),
            Action::ReadChart(kind),
        );
    }
    notebook::summary(&mut s, g, v);
    s
}
fn inspect(board: &crate::board::Board, v: &View, at: Position) -> Sheet {
    let (name, description, intent) = model::describe(v, at);
    let mut s = Sheet::new(
        if name.is_empty() {
            "Look around".into()
        } else {
            name
        },
        Icon::Look,
    );
    let occupant = v.actors.iter().find(|a| a.position == at);
    if let Some(actor) = occupant {
        s.art = Some(cast::actor(actor, 0));
        let mut facts = vec![];
        if actor.hostile {
            facts.push("Hostile")
        }
        if actor.airborne {
            facts.push("Flying")
        }
        if let Some(injury) = actor.injury {
            facts.push(injury_label(injury))
        }
        let distance;
        if !actor.is_self {
            let steps = model::chebyshev_distance(v.feet, at);
            let units = if steps == 1 { "square" } else { "squares" };
            let where_at = compass(v.feet, at);
            distance = if at.z == v.feet.z {
                format!("{steps} {units} {where_at}")
            } else {
                format!(
                    "{steps} {units} away  ·  {} {}",
                    at.z.abs_diff(v.feet.z),
                    if at.z > v.feet.z { "above" } else { "below" }
                )
            };
            facts.push(&distance);
        }
        s.prose(facts.join("    ·    "));
        if controls::challenge(v, at, actor.id) {
            s.option(
                Icon::Sword,
                format!("Attack {}…", actor.name),
                Action::Open(Page::Challenge(at, actor.id)),
            );
        }
        if actor.is_self && !v.hud.finished() {
            s.option(Icon::Character, "Character", Action::Open(Page::Hero))
        }
    } else if let Some(item) = v.items.iter().find(|i| i.position == at) {
        s.art = Some(icons::finished(item.model, item.surface))
    }
    if v.visible.iter().any(|c| c.position == at) {
        if let Some(look) = board.appearance(v, at) {
            use tor_client_common::atmosphere::{describe_atmosphere_mix, describe_surface};
            if let Some((area, mix)) = look.area.and_then(|a| a.mix.as_ref().map(|mix| (a, mix))) {
                s.prose(describe_atmosphere_mix(area, mix));
            } else if let Some(material) = look.surface {
                s.prose(capital(describe_surface(material)));
            }
            if !look.details.is_empty() {
                s.prose(capital(&look.details.join(", ")));
            }
        }
    } else {
        s.prose("You remember this place. It is out of sight.")
    }
    if v.hud.goal_position == Some(at) {
        s.prose("Goal location  ·  Marked with a violet star");
    }
    if let Some(note) = board.trap_warning(v, at) {
        s.prose(note);
    }
    s.prose(description);
    stairs::covered(&mut s, board, v, at, intent.as_ref());
    if let Some(note) = board.warning(at) {
        s.prose(note);
    }
    // The walking surface can have a disclosed trap or staircase even if
    // there is no item or body at that height.
    if let Some(ground) = board.floor_at((at.x, at.y)).filter(|p| p.z != at.z) {
        let label = if ground.z < at.z {
            "Ground below"
        } else {
            "Ground above"
        };
        let (name, _, _) = model::describe(v, ground);
        s.row(
            icons::icon(Icon::Look),
            label,
            name,
            Action::Open(Page::Inspect(ground)),
        );
    }
    let mut seen = std::collections::BTreeSet::new();
    for other in v
        .actors
        .iter()
        .filter(|a| occupant.is_none_or(|body| body.id != a.id))
        .map(|a| a.position)
        .chain(v.items.iter().map(|i| i.position))
    {
        if other.x == at.x
            && other.y == at.y
            && other.z != at.z
            && board.floor_at((at.x, at.y)) != Some(other)
            && seen.insert(other.z)
        {
            let direction = if other.z > at.z { "Above" } else { "Below" };
            let (name, _, _) = model::describe(v, other);
            s.option(
                Icon::Look,
                format!("{direction} · {name}"),
                Action::Open(Page::Inspect(other)),
            );
        }
    }
    if v.has_control && !v.hud.finished() {
        // A creature, an item or a door may own the main tap on this cell.
        // Studying a disclosed trap always targets the trap itself.
        if let Some(trap) = v
            .visible
            .iter()
            .filter(|c| c.position == at)
            .filter_map(|c| c.trap.as_ref())
            .find(|t| t.reachable && t.family.is_none())
        {
            s.option(Icon::Look, "Study trap", Action::StudyTrap(trap.id));
        }
        let walk_to_item = matches!(intent, Some(Intent::Take(_) | Intent::Fetch(_)))
            && controls::item_journey(v, at).is_some();
        if controls::bow_target(v, at).is_some() {
            match controls::launch(v, Some(at)) {
                Ok(_) => s.option(Icon::Bow, "Shoot", Action::Interact(at)),
                Err(reason) => s.prose(reason),
            }
        } else if let Some(i) = intent {
            let (icon, label) = field::verb(&i);
            match i {
                Intent::Door(..) => s.option(icon, label, Action::Door(at)),
                Intent::Fetch(_) => {
                    if walk_to_item {
                        for item in v.items.iter().filter(|i| i.position == at && !i.reachable) {
                            s.row(
                                icons::finished(item.model, item.surface),
                                quantity(&format!("Fetch {}", item.name), item.quantity),
                                &item.description,
                                Action::Fetch(at, item.id),
                            );
                        }
                    }
                }
                Intent::Take(..) | Intent::ExamineTrap(..) => {}
                _ if controls::tap(v, at).is_some() => s.option(icon, label, Action::Interact(at)),
                _ => {}
            }
        }
        for item in v.items.iter().filter(|i| i.position == at && i.reachable) {
            s.option(
                Icon::Take,
                format!("Pick up {}", item.name),
                Action::Take(item.id),
            );
            if item.quantity > 1 {
                s.option(
                    Icon::Take,
                    quantity(&format!("Choose amount of {}", item.name), item.quantity),
                    Action::Transfer(AmountEdit::Item(item.id)),
                );
            }
        }
        if walk_to_item {
            s.row(
                icons::icon(Icon::Travel),
                "Go here",
                "Your auto-pickup settings still apply.",
                Action::WalkTo(at),
            );
        }
    }
    // Keep the creature's action first. Only the observer's current ground
    // presentation is suitable for the name, art and description here.
    for item in covered_items(v, at) {
        s.row(
            icons::finished(item.model, item.surface),
            quantity(&item.name, item.quantity),
            "On the ground   ·   Inspect",
            Action::Open(Page::Ground(at, item.id)),
        );
    }
    s
}
fn covered_items(v: &View, at: Position) -> impl Iterator<Item = &model::GroundItem> {
    let covered = v.actors.iter().any(|a| a.position == at)
        || v.items.iter().filter(|i| i.position == at).nth(1).is_some();
    v.items.iter().filter(move |i| covered && i.position == at)
}
fn ground(v: &View, at: Position, id: tor_protocol::ItemTarget) -> Sheet {
    let mut s = Sheet::new("On the ground", Icon::Look);
    if let Some(item) = covered_items(v, at).find(|i| i.id == id) {
        s.art = Some(icons::finished(item.model, item.surface));
        s.prose(quantity(&item.name, item.quantity));
        s.prose(&item.description);
    } else {
        s.prose("That item is no longer in view.");
    }
    s
}
fn gear(v: &View, id: tor_protocol::ItemTarget, kit: &Loadout) -> Sheet {
    let Some(i) = v.inventory.iter().find(|i| i.id == id) else {
        return Sheet::new("No longer carried", Icon::Pack);
    };
    let mut s = Sheet::new(quantity(&i.name, i.quantity), Icon::Pack);
    s.art = Some(icons::finished(i.model, i.surface));
    if let Some(label) = &i.equipped {
        s.prose(capital(label))
    }
    s.prose(&i.description);
    if v.has_control {
        for op in controls::operations(v, i) {
            let ic = match op {
                ItemOperation::Wield if i.launch_range.is_some() => Icon::Bow,
                ItemOperation::Wield => Icon::Sword,
                ItemOperation::Equip | ItemOperation::Unequip => Icon::Shield,
                ItemOperation::Drink | ItemOperation::Eat => Icon::Food,
                ItemOperation::Read => Icon::Scroll,
                ItemOperation::Zap => Icon::Spell,
                _ => Icon::Use,
            };
            s.option(ic, capital(op.verb()), Action::Use(id, op))
        }
        if i.equipped.is_none() && controls::operations(v, i).contains(&ItemOperation::Wield) {
            let selected = kit.secondary == Some(id);
            let label = if selected {
                "Clear secondary"
            } else {
                "Set secondary"
            };
            s.row(
                icons::icon(Icon::Sword),
                label,
                "Choose a weapon to swap with your main hand. Takes no time.",
                Action::Secondary(id),
            );
        }
        if kit.quiver == Some(id) {
            s.prose("In your quiver");
        }
        if i.can_equip
            && !v.equipment.has_free_slot(id)
            && !controls::operations(v, i).contains(&ItemOperation::Wield)
        {
            s.prose("You need a free place to wear or carry this.");
        }
        if i.equipped.is_none() {
            let drop = if i.quantity > 1 {
                Action::Transfer(AmountEdit::Item(id))
            } else {
                Action::Drop(id)
            };
            s.option(Icon::Drop, "Drop", drop)
        }
    }
    for fact in details::gear_lines(v, i) {
        s.prose(fact)
    }
    s
}
fn hero(v: &View) -> Sheet {
    let mut s = Sheet::new("Your character", Icon::Character);
    if let Some(a) = v.actors.iter().find(|a| a.is_self) {
        s.art = Some(cast::actor(a, 0))
    }
    let mut facts = Vec::new();
    if let Some((hp, max)) = v.hp {
        facts.push(format!("Health  {hp} / {max}"))
    }
    for p in &v.hud.resources {
        let mut line = format!("{}  {} / {}", p.name, p.balance, p.maximum);
        if p.reserved > 0 {
            line.push_str(&format!(
                "  ({} available, {} reserved)",
                p.balance.saturating_sub(p.reserved),
                p.reserved
            ));
        }
        facts.push(line)
    }
    s.prose(facts.join("     ·     "));
    if let Some((stage, reserve, maximum)) = field::food(v) {
        let label = format!("{stage}   ·   Food reserve  {reserve} / {maximum}");
        if v.has_control {
            s.row(
                icons::icon(Icon::Food),
                label,
                "Review food in your pack",
                Action::Open(Page::Food),
            );
        } else {
            s.prose(label);
        }
    }
    if let Some(note) = field::activity(v, true) {
        s.row(
            icons::icon(Icon::Wait),
            "Current action",
            note,
            Action::Open(Page::Actions),
        );
    }
    survival::character(&mut s, v);
    if let Some(a) = v.attributes {
        s.prose(format!("Strength {}     Speed {}     Intellect {}\nWillpower {}     Awareness {}     Presence {}",a.strength,a.speed,a.intellect,a.willpower,a.awareness,a.presence))
    }
    if !v.public_effects.is_empty() {
        s.prose("Nearby effects");
        for text in details::effects(v) {
            s.prose(text)
        }
    }
    if v.has_control && v.attributes.is_some() {
        s.option(
            Icon::Star,
            "Advancement",
            Action::Growth(GrowthPage::Overview),
        )
    }
    s.option(Icon::Pack, "Open pack", Action::Open(Page::Pack));
    for i in &v.inventory {
        if let Some(label) = &i.equipped {
            s.row(
                icons::finished(i.model, i.surface),
                capital(&i.name),
                label,
                Action::Open(Page::Item(i.id)),
            )
        }
    }
    s
}
pub(super) fn injury_label(injury: Injury) -> &'static str {
    match injury {
        Injury::Healthy => "Healthy",
        Injury::Wounded => "Wounded",
        Injury::BadlyWounded => "Badly wounded",
        Injury::NearDeath => "Near death",
    }
}

fn add_attacks(sheet: &mut Sheet, v: &View) {
    for actor in controls::nearby_hostiles(v) {
        let mut bearing = capital(compass(v.feet, actor.position));
        match actor.position.z.cmp(&v.feet.z) {
            std::cmp::Ordering::Greater => bearing.push_str(", above"),
            std::cmp::Ordering::Less => bearing.push_str(", below"),
            std::cmp::Ordering::Equal => {}
        }
        sheet.row(
            cast::actor(actor, 0),
            format!("{bearing}  ·  Attack {}", actor.name),
            actor.injury.map_or("", injury_label),
            Action::Strike(actor.position, actor.id),
        );
    }
}

fn choose_height(g: &Game, v: &View, at: Position) -> Sheet {
    let mut s = Sheet::new("Choose a target", Icon::Look);
    for actor in g.aim_targets(at).unwrap_or_default() {
        let position = actor.position;
        let height = position.z.abs_diff(v.feet.z);
        let level = if height == 0 {
            "At your level".to_owned()
        } else {
            let side = if position.z > v.feet.z {
                "above"
            } else {
                "below"
            };
            let unit = if height == 1 { "tile" } else { "tiles" };
            format!("{height} {unit} {side}")
        };
        let name = if actor.is_self {
            "Yourself".to_owned()
        } else if actor.name.trim().is_empty() {
            "Unknown figure".to_owned()
        } else {
            capital(&actor.name)
        };
        s.row(
            cast::actor(actor, 0),
            format!("{level} · {name}"),
            match (actor.hostile, actor.airborne) {
                (true, true) => "Hostile · Flying",
                (true, false) => "Hostile",
                (false, true) => "Flying",
                _ => "",
            },
            Action::AimAt(position, actor.id),
        );
    }
    s.option(Icon::Back, "Back to aiming", Action::Back);
    s
}

fn actions(v: &View, kit: &Loadout) -> Sheet {
    let mut s = Sheet::new("Nearby", Icon::Use);
    if !v.has_control {
        s.prose("You are watching this adventure.");
        return s;
    }
    if v.hud.personal.bear_trapped() {
        s.prose("A bear trap holds you. Try to move to struggle in place. Waiting won't free you.");
        if v.can_act && v.picture_current {
            s.option(Icon::Use, "Struggle free", Action::Struggle);
        }
    }
    survival::work(&mut s, v);
    let recovering = v.hud.personal.is_recovering();
    if recovering {
        s.row(
            icons::icon(Icon::Wait),
            "Finish recovery",
            "Finish your last action without spending another turn.",
            Action::Wait,
        );
    }
    survival::add_holds(&mut s, v);
    add_attacks(&mut s, v);
    for cell in &v.visible {
        if let Some(d) = cell.door.as_ref().filter(|d| d.reachable) {
            let loc = compass(v.feet, cell.position);
            let verb = if d.open { "Close" } else { "Open" };
            s.option(
                Icon::Door,
                format!("{verb} {}  ·  {loc}", d.name),
                Action::Door(cell.position),
            )
        }
        if let Some(trap) = cell
            .trap
            .as_ref()
            .filter(|t| t.reachable && t.family.is_none())
        {
            s.option(
                Icon::Look,
                format!("Study trap  ·  {}", compass(v.feet, cell.position)),
                Action::StudyTrap(trap.id),
            )
        }
        if cell.position == v.feet {
            if cell.stairs_up {
                s.option(Icon::Up, "Ascend", Action::Step(Direction::Up))
            }
            if cell.stairs_down {
                s.option(Icon::Down, "Descend", Action::Step(Direction::Down))
            }
        }
    }
    if v.items.iter().any(|i| i.reachable) {
        s.option(Icon::Take, "Pick up", Action::Open(Page::Loot))
    }
    if v.has_planes {
        s.option(Icon::Star, "Plane travel", Action::Open(Page::PlaneTravel))
    }
    s.option(Icon::Spell, "Skills", Action::Open(Page::Skills));
    if !recovering {
        s.option(Icon::Wait, "Wait", Action::Wait);
    }
    if controls::launchers(v).next().is_some() {
        let label = v
            .inventory
            .iter()
            .find(|i| Some(i.id) == kit.quiver)
            .map(|i| quantity(&i.name, i.quantity))
            .unwrap_or_else(|| "Choose ammunition without spending a turn.".into());
        s.row(icons::icon(Icon::Bow), "Quiver", label, Action::Quiver);
    }
    if let Some(item) = v
        .inventory
        .iter()
        .find(|i| Some(i.id) == kit.secondary && i.equipped.is_none())
    {
        s.row(
            icons::finished(item.model, item.surface),
            "Swap weapons",
            format!("Wield {}. Changing weapons takes time.", item.name),
            Action::SwapWeapons,
        );
    } else if held_weapons(v).count() == 1 && kit.secondary.is_none() {
        s.row(
            icons::icon(Icon::Sword),
            "Stow weapon",
            "Put it away as your secondary weapon.",
            Action::SwapWeapons,
        );
    }
    if crate::game::Rest::available(v) {
        s.row(
            icons::icon(Icon::Wait),
            "Rest up to 5 turns",
            "Time and hunger advance. Any tap or key stops the next wait.",
            Action::Rest,
        );
    }
    s
}
fn compass(from: Position, to: Position) -> &'static str {
    match (
        to.x.saturating_sub(from.x).signum(),
        to.y.saturating_sub(from.y).signum(),
    ) {
        (-1, -1) => "northwest",
        (0, -1) => "north",
        (1, -1) => "northeast",
        (-1, 0) => "west",
        (1, 0) => "east",
        (-1, 1) => "southwest",
        (0, 1) => "south",
        (1, 1) => "southeast",
        _ => "here",
    }
}
fn supplies(g: &Game, v: &View) -> Sheet {
    let mut s = Sheet::new("Choose supplies", Icon::Spell);
    let Some(pending) = &g.skill else { return s };
    let Some(a) = pending.ability(v) else {
        return s;
    };
    s.name = capital(&a.name);
    let needs = details::needs(a);
    match pending.target {
        model::AbilityTarget::Actor(id) => {
            if let Some(actor) = v.actors.iter().find(|actor| actor.id == id) {
                let who = if actor.is_self {
                    "yourself"
                } else {
                    &actor.name
                };
                s.prose(format!("For {who} · {needs}"));
            }
        }
        _ => s.prose(needs),
    }
    if pending.automatic() && v.inventory.is_empty() {
        if !a.supplies.is_empty() {
            s.prose("Choose a stack from the ground.");
        }
    } else if pending.automatic() {
        s.row(
            icons::icon(Icon::Pack),
            "Use from pack",
            "Choose automatically from what you carry.",
            Action::UsePackSupplies,
        );
    } else if let Some((units, name)) = pending.missing(a) {
        s.prose(format!(
            "Still needed · {units} {name}. Select a stack again to remove it."
        ));
    } else {
        s.row(
            icons::icon(Icon::Use),
            "Use selected supplies",
            "Use only the stacks marked below.",
            Action::UseSelectedSupplies,
        );
    }
    if a.supplies.is_empty() {
        s.prose("You see no matching supplies within reach.");
    }
    for row in &a.supplies {
        let (art, place) = if row.carried {
            let Some(i) = v.inventory.iter().find(|i| i.id == row.item) else {
                continue;
            };
            (
                icons::finished(i.model, i.surface),
                "In your pack".to_owned(),
            )
        } else {
            let Some(i) = v.items.iter().find(|i| i.id == row.item) else {
                continue;
            };
            let at = if i.position == v.feet {
                "at your feet"
            } else {
                compass(v.feet, i.position)
            };
            (
                icons::finished(i.model, i.surface),
                format!("Ground · {at}"),
            )
        };
        let cost = &a.supply_costs[usize::from(row.cost_ordinal)];
        let state = if pending.selected(row.item) {
            "Selected"
        } else {
            "Choose"
        };
        s.row(
            art,
            quantity(row.label(), row.quantity),
            format!("{state} · {place} · {}", cost.name),
            Action::ChooseSupply(row.item),
        );
    }
    s
}

fn content(g: &Game) -> Sheet {
    use Action::*;
    match g.page {
        Page::Scenarios => {
            let mut s = Sheet::new("Choose an adventure", Icon::Compass);
            for (i, id) in g.scenarios.iter().enumerate() {
                let art = match id.as_str() {
                    "rogue" => icons::item(model::ItemModel::Amulet),
                    "sunken-wilds" => cast::sprite(model::CreatureModel::Dragon, false, 0),
                    "peaceful-menagerie" => cast::sprite(model::CreatureModel::Emu, false, 0),
                    "understone-passage" => icons::item(model::ItemModel::Torch),
                    "haunted-chapel" => cast::sprite(model::CreatureModel::Ghost, false, 0),
                    "mob-arena" => icons::icon(Icon::Sword),
                    "rogue-tutorial" | "tutorial" => icons::icon(Icon::Scroll),
                    _ => icons::icon(Icon::Map),
                };
                s.row(art, scenario_name(id), synopsis(id), Scenario(i))
            }
            return s;
        }
        Page::Saves => {
            let mut s = Sheet::new("Saved adventures", Icon::Save);
            for (i, save) in g.saves.iter().enumerate() {
                let detail = format!("{}    ·    Seed {}", save.saved_at, save.seed);
                s.row(icons::icon(Icon::Save), &save.name, detail, Load(i))
            }
            return s;
        }
        Page::Pause => {
            let mut s = Sheet::new("Adventure menu", Icon::Menu);
            s.option(Icon::Play, "Keep playing", Back);
            s.option(Icon::Help, "How to play", Open(Page::Help));
            s.option(
                Icon::Gear,
                if g.touch {
                    "Hide movement pad"
                } else {
                    "Show movement pad"
                },
                Touch,
            );
            if g.view.as_ref().is_some_and(|v| v.has_control) {
                s.option(Icon::Take, g.filters.label(), Open(Page::AutoPickup));
            }
            if g.can_edit_shortcuts() {
                s.option(Icon::Star, "Shortcuts", Open(Page::Shortcuts));
            }
            if !g.external {
                s.option(Icon::Save, "Save and return to title", Leave(false));
            }
            let label = if g.view.as_ref().is_some_and(|v| v.has_control) {
                "Save and quit"
            } else {
                "Leave game"
            };
            s.option(Icon::Close, label, Leave(true));
            return s;
        }
        _ => (),
    }
    let v = g
        .view
        .as_deref()
        .expect("only an adventure opens play panels");
    match g.page {
        Page::Hero => hero(v),
        Page::Journal => journal(g, v),
        Page::PlaneSight | Page::PlaneTravel => {
            planes::sheet(v, g.page == Page::PlaneTravel, g.ready)
        }
        Page::Entries => notebook::entries(g, v),
        Page::Places => notebook::places(v),
        Page::Stairs => stairs::list(g, v),
        Page::Item(id) => gear(v, id, &g.loadout),
        Page::Actions => actions(v, &g.loadout),
        Page::AimHeight(at) => choose_height(g, v, at),
        Page::Targets => {
            let mut s = Sheet::new("Who will you attack?", Icon::Sword);
            add_attacks(&mut s, v);
            s
        }
        Page::Holds => {
            let mut s = Sheet::new("Which hold will you escape?", Icon::Stop);
            survival::add_holds(&mut s, v);
            s
        }
        Page::Growth => training::sheet(g, v),
        Page::Inspect(at) => {
            let mut s = inspect(&g.board, v, at);
            if g.aim.is_some() {
                s.rows.retain(|r| {
                    matches!(
                        r.action,
                        None | Some(Open(Page::Inspect(_) | Page::Ground(..)))
                    )
                });
                s.option(Icon::Back, "Back to aiming", Back);
            }
            s
        }
        Page::Ground(at, id) => ground(v, at, id),
        Page::Challenge(at, id) => {
            let mut s = Sheet::new("Start a fight?", Icon::Sword);
            s.option(Icon::Look, "Leave alone", Back);
            if let Some(actor) = v
                .actors
                .iter()
                .find(|a| a.id == id && a.position == at)
                .filter(|_| controls::challenge(v, at, id))
            {
                s.art = Some(cast::actor(actor, 0));
                s.prose(format!("The {} isn't hostile. Strike anyway?", actor.name));
                s.option(
                    Icon::Sword,
                    format!("Attack {}", actor.name),
                    AttackConfirmed(at, id),
                );
            } else {
                s.prose("That creature is no longer in reach.");
            }
            s
        }
        Page::Shortcuts => {
            let mut s = Sheet::new("Shortcuts", Icon::Star);
            s.prose("Tap a shortcut or press 1 or 2. Items open for review. Skills can take a turn immediately.");
            for slot in Slot::BOTH {
                let (art, detail) = shortcuts::face(g.shortcut(v, slot)).map_or_else(
                    || (icons::icon(Icon::Plus), "Choose a skill or item".into()),
                    |face| (face.art, face.name),
                );
                s.row(
                    art,
                    format!("Shortcut {}", slot.key()),
                    detail,
                    Open(Page::Assign(slot)),
                );
            }
            s.prose("Shortcuts reset when you leave this adventure.");
            s.option(Icon::Play, "Done", Open(Page::Field));
            s
        }
        Page::Assign(slot) => {
            let mut s = Sheet::new(format!("Shortcut {}", slot.key()), Icon::Star);
            s.option(Icon::Spell, "Choose a skill", Open(Page::AssignSkill(slot)));
            s.option(Icon::Pack, "Choose an item", Open(Page::AssignItem(slot)));
            if g.shortcuts.slots[slot as usize].is_some() {
                s.option(Icon::Close, "Clear shortcut", Bind(slot, None));
            }
            s
        }
        Page::Pack | Page::Identify | Page::Food | Page::AssignItem(_) => {
            let identify = g.page == Page::Identify;
            let food = g.page == Page::Food;
            let mut s = if food {
                Sheet::new("Food in your pack", Icon::Food)
            } else if let Page::AssignItem(slot) = g.page {
                Sheet::new(format!("Shortcut {} · Items", slot.key()), Icon::Pack)
            } else {
                Sheet::new(
                    if identify {
                        "Identify an item"
                    } else {
                        "Your pack"
                    },
                    Icon::Pack,
                )
            };
            for i in &v.inventory {
                if food && !i.edible {
                    continue;
                }
                if identify && v.identify.as_ref().is_none_or(|ids| !ids.contains(&i.id)) {
                    continue;
                }
                let detail = details::pack_detail(v, i);
                let detail = if g.loadout.secondary == Some(i.id) {
                    format!("Secondary  ·  {detail}")
                } else if g.loadout.quiver == Some(i.id) {
                    format!("Quivered  ·  {detail}")
                } else {
                    detail
                };
                s.row(
                    icons::finished(i.model, i.surface),
                    quantity(&i.name, i.quantity),
                    detail,
                    if identify {
                        Identify(Some(i.id))
                    } else if let Page::AssignItem(slot) = g.page {
                        Bind(slot, Some(model::HotbarEntry::Item(i.id)))
                    } else {
                        Open(Page::Item(i.id))
                    },
                );
            }
            if s.rows.is_empty() {
                s.prose(if food {
                    "Nothing in your pack is known to be edible."
                } else {
                    "Nothing here."
                })
            } else if food {
                s.prose("Choose a meal to inspect it. Select Eat to use one serving.");
            }
            if identify {
                s.option(Icon::Back, "Skip identification", Identify(None))
            }
            s
        }
        Page::Gather => {
            let mut s = Sheet::new("Choose what to pick up", Icon::Take);
            for i in v.items.iter().filter(|i| i.reachable && v.has_control) {
                let (label, detail) = if let Some(row) = g.pickup.selected(i.id) {
                    let n = row.quantity.unwrap_or(i.quantity);
                    let verb = if i.quantity == 1 {
                        "Remove".to_owned()
                    } else {
                        format!("{n} of {}   ·   Change amount or remove", i.quantity)
                    };
                    (format!("Selected   ·   {}", capital(&i.name)), verb)
                } else {
                    let verb = if i.quantity == 1 {
                        "Select"
                    } else {
                        "Choose how many"
                    };
                    (quantity(&i.name, i.quantity), verb.to_owned())
                };
                s.row(
                    icons::finished(i.model, i.surface),
                    label,
                    detail,
                    Transfer(AmountEdit::Item(i.id)),
                );
            }
            s
        }
        Page::Loot => {
            let mut s = Sheet::new("Within reach", Icon::Take);
            let mut reachable = v.items.iter().filter(|i| i.reachable && v.has_control);
            let first = reachable.next();
            let several = reachable.next().is_some();
            if several {
                s.option(Icon::Take, "Choose items and amounts", Open(Page::Gather));
            }
            for item in v.items.iter().filter(|i| i.reachable) {
                s.row(
                    icons::finished(item.model, item.surface),
                    quantity(&item.name, item.quantity),
                    &item.description,
                    if v.has_control {
                        Take(item.id)
                    } else {
                        Open(Page::Inspect(item.position))
                    },
                );
            }
            if let Some(i) = first.filter(|i| !several && i.quantity > 1) {
                s.option(
                    Icon::Take,
                    "Choose how many",
                    Transfer(AmountEdit::Item(i.id)),
                )
            }
            if s.rows.is_empty() {
                s.prose("There is nothing to pick up here.")
            }
            s
        }
        Page::Skills | Page::AssignSkill(_) => {
            let mut s = if let Page::AssignSkill(slot) = g.page {
                Sheet::new(format!("Shortcut {} · Skills", slot.key()), Icon::Spell)
            } else {
                Sheet::new("Skills", Icon::Spell)
            };
            if !v.has_control {
                s.prose("You are watching this adventure.");
                return s;
            }
            for (index, a) in v.abilities.iter().enumerate() {
                let (name, detail) = details::skill(v, index);
                let action = if let Page::AssignSkill(slot) = g.page {
                    Bind(slot, Some(model::HotbarEntry::Ability(a.id.clone())))
                } else {
                    Ability(a.id.clone())
                };
                s.row(shortcuts::skill_art(a), name, detail, action);
            }
            if s.rows.is_empty() {
                s.prose("No skills available.")
            }
            s
        }
        Page::Supplies => supplies(g, v),
        Page::Projectiles => {
            let mut s = Sheet::new("Choose what to fire or throw", Icon::Bow);
            if let Some(choice) = &g.shot {
                if choice.ammunition {
                    s.name = if g.quivering() {
                        "Choose your quiver"
                    } else {
                        "Choose ammunition"
                    }
                    .into();
                }
                for (i, id) in choice.items.iter().enumerate() {
                    if let Some(item) = v.inventory.iter().find(|item| item.id == *id) {
                        s.row(
                            icons::finished(item.model, item.surface),
                            quantity(&item.name, item.quantity),
                            if Some(*id) == g.loadout.quiver {
                                "Quivered"
                            } else {
                                item.equipped.as_deref().unwrap_or("In your pack")
                            },
                            Projectile(ProjectileStep::Choose(i)),
                        )
                    }
                }
                if s.rows.is_empty() {
                    s.prose("You have nothing suitable to fire or throw.")
                }
                if choice.previous {
                    s.option(Icon::Up, "Previous", Projectile(ProjectileStep::Previous))
                }
                if choice.next {
                    s.option(Icon::Down, "More", Projectile(ProjectileStep::Next))
                }
            }
            s
        }
        _ => unreachable!("not a panel"),
    }
}

// Break on complete controls. Prose may flow across a page, but a row's
// picture and its hit target always remain on the same page.
impl Frame {
    pub(super) fn sheet(&mut self, g: &mut Game, c: &mut Canvas) {
        if g.page == Page::Help {
            self.guide(g, c);
            return;
        }
        if g.page == Page::AutoPickup {
            self.filters(g, c);
            return;
        }
        if g.page == Page::Amount {
            self.amount(g, c);
            return;
        }
        let sheet = content(g);
        let footer = if g.page == Page::Gather { 70 } else { 0 };
        let w = (c.w - 130).min(750);
        // All seven menu rows fit at minimum height without a paging footer.
        let (height, trim) = if g.page == Page::Pause {
            (c.h - 32, 126)
        } else {
            (c.h - 72, 165)
        };
        let row_width = w - 54;
        enum Line<'a> {
            Text(String),
            Button(&'a Row, Vec<String>),
        }
        let mut pages = vec![Vec::new()];
        let mut used = 0;
        let mut longest = 0;
        let mut saved_page = None;
        let (start, order) = sheet
            .archive
            .as_ref()
            .map_or((sheet.rows.len(), &[][..]), |a| {
                (a.start, a.order.as_slice())
            });
        let rows = sheet.rows[..start]
            .iter()
            .chain(order.iter().map(|&i| &sheet.rows[i]));
        for (index, row) in rows.enumerate() {
            if index == start {
                saved_page = Some(pages.len());
                pages.push(vec![]);
                used = 0;
            }
            let lines = if matches!(
                row.action,
                Some(
                    Action::Ability(_)
                        | Action::ChooseSupply(_)
                        | Action::Bind(_, Some(model::HotbarEntry::Ability(_)))
                )
            ) {
                // Keep the range and resource costs inside the same touch
                // target. Long authored lists can continue on another page.
                let detail = c.wrap(&row.detail, 18, row_width - 105);
                let cut = detail.len().min(3);
                let mut lines = vec![Line::Button(row, detail[..cut].to_vec())];
                if cut < detail.len() {
                    lines.extend(
                        c.wrap(&detail[cut..].join(" "), 22, row_width - 28)
                            .into_iter()
                            .map(Line::Text),
                    );
                }
                lines
            } else if row.action.is_some() {
                vec![Line::Button(row, vec![])]
            } else {
                c.wrap(&row.name, 22, row_width - 28)
                    .into_iter()
                    .map(Line::Text)
                    .collect()
            };
            for line in lines {
                let h = match &line {
                    Line::Text(_) => 30,
                    Line::Button(b, _) if b.detail.is_empty() => 60,
                    Line::Button(_, detail) => 72 + 22 * detail.len().saturating_sub(1) as i32,
                };
                if used + h > height - trim - footer {
                    pages.push(vec![]);
                    used = 0;
                }
                pages.last_mut().unwrap().push((used, line, h));
                used += h;
                longest = longest.max(used);
            }
            if row.action.is_none() {
                used += 8
            }
        }
        g.page_index = g.page_index.min(pages.len() - 1);
        let h = if pages.len() > 1 {
            height
        } else {
            (longest + 126 + footer).clamp(200, height)
        };
        let r = Rect::new((c.w - w) / 2, (c.h - h) / 2, w, h);
        c.panel(r, 0xaf8e56, 0x101b2b);
        let xx = r.x + 27;
        let y = r.y + 44;
        if let Some(t) = sheet.art {
            c.tile(&t, Rect::new(xx - 4, y - 28, 56, 56))
        }
        if let Some(saved) = saved_page {
            notebook::heading(self, c, r, g.page_index, saved);
        } else {
            c.line(xx + 64, y, &sheet.name, 33, LIGHT, w - 190);
        }
        c.rule(xx, r.y + 84, row_width, 0x705d48);
        for &(dy, ref entry, rh) in &pages[g.page_index] {
            let y = r.y + 99 + dy;
            match entry {
                Line::Text(text) => c.text(xx + 14, y + 14, text, 22, 0xd2e1df),
                Line::Button(row, detail) => {
                    let bounds = Rect::new(xx, y, row_width, rh - 7);
                    let selected = matches!(&row.action, Some(Action::Transfer(AmountEdit::Item(id))) if g.pickup.selected(*id).is_some());
                    let hot =
                        self.plate(c, bounds, &row.name, row.action.clone().unwrap(), selected);
                    let cy = bounds.center().1;
                    let n = if row.detail.is_empty() { 36 } else { 46 };
                    if let Some(t) = &row.art {
                        c.tile(t, Rect::new(xx + 34 - n / 2, cy - n / 2, n, n))
                    }
                    let max = row_width - 105;
                    let ty = if row.detail.is_empty() { cy } else { y + 21 };
                    c.line(
                        xx + 70,
                        ty,
                        &row.name,
                        23,
                        if hot { GOLD } else { LIGHT },
                        max,
                    );
                    if !detail.is_empty() {
                        for (i, line) in detail.iter().enumerate() {
                            c.line(xx + 70, y + 45 + i as i32 * 22, line, 18, MUTED, max)
                        }
                    } else if !row.detail.is_empty() {
                        c.line(xx + 70, cy + 13, &row.detail, 18, MUTED, max)
                    }
                    let selected = matches!(row.action, Some(Action::ChooseSupply(id)) if g.skill.as_ref().is_some_and(|s| s.selected(id)));
                    c.diamond(
                        xx + row_width - 22,
                        cy,
                        if selected { 8 } else { 4 },
                        if selected || hot { GOLD } else { EDGE },
                    );
                }
            }
        }
        if footer > 0 {
            let bottom = if pages.len() > 1 { 132 } else { 76 };
            self.gather_footer(g, c, Rect::new(xx, r.y + h - bottom, row_width, 56));
        }
        if pages.len() > 1 {
            self.paging(
                g,
                c,
                Rect::new(r.center().0 - 130, r.y + h - 62, 260, 50),
                pages.len(),
            );
        }
        self.button(
            c,
            Rect::new(r.x + w - 79, r.y + 18, 54, 52),
            Icon::Close,
            "Back",
            Action::Back,
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{cell, view};
    use tor_protocol::{AtmosphereMixView, AtmosphereView, FaceOverrideView};

    #[test]
    fn a_crowded_shot_waits_for_a_height_and_escape_keeps_the_bow_ready() {
        use tor_protocol::{ActorTarget, ProjectileRangeView};
        let mut v = view();
        let low = cell(1, 0);
        let mut high = low.clone();
        high.position.z += 2;
        high.key = "raised".into();
        let mut bird = v.actors.iter().find(|a| !a.is_self).unwrap().clone();
        bird.id = ActorTarget::from_digest([33; 32]);
        bird.name = "bat".into();
        bird.position = high.position;
        let at = bird.position;
        v.actors.push(bird);
        v.visible = vec![cell(0, 0), low, high];
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        g.receive(Box::new(v), 0);
        g.projectile(Some(Shot {
            aiming: true,
            range: Some(ProjectileRangeView {
                short_cells: 1,
                long_cells: 5,
            }),
            ..Shot::default()
        }));
        g.cursor = Some(at);
        let pick = Action::Cell(at, false);
        assert!(matches!(g.act(pick.clone(), 1), Effect::None));
        let sheet = content(&g);
        let upper = sheet
            .rows
            .iter()
            .find(|r| r.name == "2 tiles above · Bat")
            .unwrap()
            .action
            .clone()
            .unwrap();
        assert!(sheet
            .rows
            .iter()
            .any(|r| r.name == "At your level · Sentinel"));
        assert!(matches!(
            g.act(Action::Step(Direction::East), 2),
            Effect::None
        ));
        assert!(matches!(g.act(Action::Back, 3), Effect::None));
        assert_eq!(
            (g.page, g.aim.clone(), g.cursor),
            (Page::Field, Some(Aim::Shot), Some(at))
        );
        assert!(g.shot.as_ref().unwrap().aiming && g.ready);
        assert!(matches!(g.act(upper.clone(), 4), Effect::None));
        // A shorter selected delivery cannot aim at the upper body.
        g.shot.as_mut().unwrap().range.as_mut().unwrap().long_cells = 1;
        assert!(matches!(g.act(pick, 5), Effect::None));
        assert!(!content(&g).rows.iter().any(|r| r.name.contains("Bat")));
        assert!(matches!(g.act(upper.clone(), 6), Effect::None));
        let mut next = g.view.as_deref().unwrap().clone();
        next.shown.revision += 1;
        g.receive(Box::new(next), 7);
        assert_eq!(g.page, Page::Field);
        assert!(g.aim.is_none());
        assert!(matches!(g.act(upper, 8), Effect::None));
    }

    #[test]
    fn a_height_choice_never_turns_an_invalid_enemy_into_a_healing_target() {
        use tor_client_common::test_support::{ability, observation};
        use tor_protocol::AbilityTargetKind;
        let mut v = view();
        let high = Position {
            z: v.feet.z + 2,
            ..v.feet
        };
        let enemy = v.actors.iter_mut().find(|a| !a.is_self).unwrap();
        enemy.position = high;
        enemy.hostile = true;
        let mut help = ability("help");
        help.target_kind = AbilityTargetKind::SelfOrAlly;
        v.abilities = vec![model::Ability::project(&observation(), help)];
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        g.receive(Box::new(v), 0);
        g.act(Action::Ability("help".into()), 1);
        assert!(matches!(g.act(Action::Cell(high, false), 2), Effect::None));
        assert_ne!(g.page, Page::Field);
        let sheet = content(&g);
        assert!(!sheet.rows.iter().any(|r| r.name.contains("Sentinel")));
        let own = sheet
            .rows
            .iter()
            .find(|r| r.name.contains("Yourself"))
            .unwrap()
            .action
            .clone()
            .unwrap();
        let Effect::Send(sent) = g.act(own, 3) else {
            panic!("expected the chosen heal")
        };
        let hero = g
            .view
            .as_ref()
            .unwrap()
            .actors
            .iter()
            .find(|a| a.is_self)
            .unwrap();
        assert!(
            matches!(sent.command, model::Cmd::Ability(_, model::AbilityTarget::Actor(id)) if id == hero.id)
        );
    }

    #[test]
    fn pause_offers_opt_in_pickup_only_to_the_player_without_hiding_quit() {
        for controller in [true, false] {
            let mut v = view();
            v.has_control = controller;
            let mut g = Game {
                view: Some(Box::new(v)),
                ready: true,
                page: Page::Pause,
                touch: true,
                ..Game::default()
            };
            let mut f = Frame::default();
            f.sheet(&mut g, &mut Canvas::new(960, 580));
            assert_eq!(
                f.buttons.iter().any(|b| b.label == "Auto-pickup · Off"),
                controller
            );
            assert!(f.buttons.iter().any(|b| b.label
                == if controller {
                    "Save and quit"
                } else {
                    "Leave game"
                }));
        }
    }

    #[test]
    fn wield_uses_the_weapon_icon_and_shows_a_bow_for_launchers() {
        let mut v = crate::tests::observed_view(
            tor_client_common::test_support::portable_light_observation(false),
        );
        let id = v.inventory[0].id;
        let slot = tor_protocol::EquipmentSlot {
            id: "weapon".into(),
            name: "Hand".into(),
            equipped_phrase: "in hand".into(),
            requires_attack: true,
        };
        let offered = v.equipment.items.iter_mut().find(|i| i.item == id).unwrap();
        offered.slot = Some(slot.clone());
        offered.equipped_slot = None;
        v.equipment.slots = vec![slot];
        v.inventory[0].can_equip = true;
        v.inventory[0].equipped = None;
        for (range, expected) in [
            (None, Icon::Sword),
            (
                Some(tor_protocol::ProjectileRangeView {
                    short_cells: 3,
                    long_cells: 6,
                }),
                Icon::Bow,
            ),
        ] {
            v.inventory[0].launch_range = range;
            let sheet = gear(&v, id, &Loadout::default());
            let action = sheet.rows.iter().find(|r| r.name == "Wield").unwrap();
            assert!(action.art.as_ref() == Some(&icons::icon(expected)));
        }
    }

    #[test]
    fn plane_sight_lists_public_bearings_without_keys_or_interactions() {
        use tor_protocol::{EchoActor, PlaneEcho, PlaneRef, PlaneView};
        let mut o = tor_client_common::test_support::observation();
        o.position = cell(0, 0).position;
        let layer = PlaneEcho {
            plane: PlaneRef {
                key: "hidden-neighbor".into(),
                description: "an old forest".into(),
                known: false,
            },
            cells: vec![],
            actors: vec![
                EchoActor {
                    position: Position { x: 2, y: -3, z: 1 },
                    name: "stag".into(),
                },
                EchoActor {
                    position: o.position,
                    name: String::new(),
                },
            ],
        };
        o.plane = Some(PlaneView {
            plane: PlaneRef {
                key: "secret-plane".into(),
                description: "a veil of ash".into(),
                known: false,
            },
            echoes: vec![layer],
        });
        let mut v = crate::tests::observed_view(o);
        v.has_control = false;
        let mut g = Game::default();
        g.receive(Box::new(v), 0);
        g.open(Page::Journal);
        let journal = content(&g);
        let open = journal
            .rows
            .into_iter()
            .find(|r| r.name == "Plane sight")
            .expect("open the plane descriptions from the journal")
            .action
            .unwrap();
        assert!(matches!(g.act(open, 1), Effect::None));
        let sheet = content(&g);
        assert!(sheet.rows.iter().all(|r| r.action.is_none()));
        let text: Vec<_> = sheet.rows.iter().map(|r| r.name.as_str()).collect();
        assert!(text.contains(&"You are in a veil of ash."));
        assert!(text.contains(&"You glimpse an old forest."));
        let near = text.iter().position(|n| *n == "Figure  ·  Here").unwrap();
        let far = text
            .iter()
            .position(|n| *n == "Stag  ·  2 east  ·  3 north  ·  1 up")
            .unwrap();
        assert!(near < far);
        assert!(!text
            .iter()
            .any(|n| n.contains("secret-plane") || n.contains("hidden-neighbor")));
        assert!(matches!(g.act(Action::Back, 2), Effect::None));
        assert_eq!(g.page, Page::Journal);

        let cleared = view();
        g.receive(Box::new(cleared), 3);
        g.open(Page::Journal);
        let quiet = content(&g);
        assert!(quiet.rows.iter().all(|r| r.name != "Plane sight"));
    }

    #[test]
    fn look_sees_the_disclosed_grate_on_top_but_never_the_dark_or_hidden_side() {
        let mut v = view();
        v.actors.clear();
        v.feet = cell(0, 0).position;
        let mut floor = cell(2, 1);
        floor.position.z = -1;
        floor.wall = true;
        floor.face_overrides = vec![
            FaceOverrideView {
                face: 5,
                marks: vec!["relief.grate".into()],
                ..Default::default()
            },
            FaceOverrideView {
                face: 0,
                marks: vec!["relief.beams".into()],
                ..Default::default()
            },
        ];
        let air = cell(2, 1);
        let at = air.position;
        v.visible = vec![floor, air];
        for (lit, faces, expected) in [(true, 33, true), (true, 1, false), (false, 33, false)] {
            v.visible[0].lit = lit;
            v.visible[0].visible_faces = faces;
            let mut board = crate::board::Board::default();
            board.update(None, &v, 0);
            let prose: Vec<_> = inspect(&board, &v, at)
                .rows
                .into_iter()
                .map(|r| r.name)
                .collect();
            assert_eq!(
                prose.iter().any(|s| s.contains("grating")),
                expected,
                "{prose:?}"
            );
            assert!(!prose.iter().any(|s| s.contains("beam")), "{prose:?}");
        }
    }

    #[test]
    fn an_item_on_a_landing_offers_one_safe_walk_in_addition_to_fetch() {
        let mut v = crate::tests::observed_view(crate::tests::skills::aid());
        let at = v.items[0].position;
        v.actors.retain(|a| a.is_self);
        v.feet = cell(0, 0).position;
        v.visible
            .iter_mut()
            .find(|c| c.position == at)
            .unwrap()
            .stairs_down = true;
        let mut board = crate::board::Board::default();
        board.update(None, &v, 0);
        let sheet = inspect(&board, &v, at);
        let walks: Vec<_> = sheet.rows.iter().filter(|r| r.name == "Go here").collect();
        assert_eq!(walks.len(), 1);
        let fetch = sheet
            .rows
            .iter()
            .find(|r| r.name.starts_with("Fetch "))
            .unwrap();
        assert!(walks[0].action.is_some());
        assert_ne!(walks[0].action, fetch.action);
        assert!(sheet.rows.iter().any(|r| r.name == "Stairs leading down"));

        for i in 0..4 {
            let mut changed = v.clone();
            match i {
                0 => changed.has_control = false,
                1 => changed.picture_current = false,
                2 => changed.feet = at,
                _ => {
                    let mut actor = changed.actors[0].clone();
                    actor.is_self = false;
                    actor.position = at;
                    changed.actors.push(actor);
                }
            }
            assert!(!inspect(&board, &changed, at)
                .rows
                .iter()
                .any(|r| r.name == "Go here"));
        }
    }

    #[test]
    fn nearby_attacks_use_compass_order_and_include_height_and_injury() {
        let mut v = view();
        let mut east = v.actors.iter().find(|a| !a.is_self).unwrap().clone();
        v.actors.retain(|a| a.is_self);
        east.hostile = true;
        east.name = "kestrel".into();
        east.injury = Some(Injury::Wounded);
        east.position = v.feet;
        east.position.x += 1;
        east.position.z += 1;
        let mut west = east.clone();
        west.id = tor_protocol::ActorTarget::from_digest([35; 32]);
        west.injury = None;
        west.position.x -= 2;
        west.position.z -= 1;
        let mut head = west.clone();
        head.position.z += 1;
        v.actors.extend([head, west, east]);
        for _ in 0..2 {
            let options = actions(&v, &Loadout::default());
            let attacks: Vec<_> = options
                .rows
                .iter()
                .filter(|r| r.name.contains("Attack"))
                .collect();
            assert_eq!(attacks.len(), 2);
            assert_eq!(attacks[0].name, "East, above  ·  Attack kestrel");
            assert_eq!(attacks[0].detail, "Wounded");
            assert_eq!(attacks[1].name, "West  ·  Attack kestrel");
            assert_eq!(attacks[1].detail, "");
            v.actors.reverse();
        }
    }

    #[test]
    fn struggling_is_offered_only_for_an_active_bear_trap() {
        use tor_protocol::{
            ConditionPhase, ContentRef, EffectAppearance, EffectCue, PersonalCondition,
        };
        let mut v = view();
        let origin = v.feet;
        let mut door = cell(origin.x + 1, origin.y);
        door.door = Some(tor_protocol::DoorView {
            id: tor_protocol::DoorTarget::from_digest([18; 32]),
            name: "Gate".into(),
            description: String::new(),
            approaches: Vec::new(),
            asset: None,
            open: false,
            reachable: true,
        });
        v.visible = vec![door];
        v.hud.personal.conditions = vec![PersonalCondition {
            condition: ContentRef {
                id: "fixture.jaws".into(),
                name: "Held".into(),
            },
            phase: ConditionPhase::Protection,
            remaining_ticks: None,
            appearance: EffectAppearance::StatusIndicator,
            cue: EffectCue::Status,
            bear_trap: false,
        }];
        assert!(matches!(
            controls::direction(&v, tor_protocol::Direction::East),
            model::Cmd::Door(..)
        ));
        assert!(!actions(&v, &Loadout::default())
            .rows
            .iter()
            .any(|r| r.name == "Struggle free"));
        v.hud.personal.conditions[0].phase = ConditionPhase::Active;
        v.hud.personal.conditions[0].bear_trap = true;
        assert!(matches!(
            controls::direction(&v, tor_protocol::Direction::East),
            model::Cmd::Move(tor_protocol::Direction::East)
        ));
        let row = actions(&v, &Loadout::default())
            .rows
            .into_iter()
            .find(|r| r.name == "Struggle free")
            .expect("escape in Actions");
        let mut g = Game {
            view: Some(Box::new(v)),
            ready: true,
            page: Page::Actions,
            ..Game::default()
        };
        let escape = row.action.unwrap();
        assert!(
            matches!(g.act(escape.clone(), 0), crate::game::Effect::Send(input) if matches!(input.command, model::Cmd::Move(_)))
        );
        g.view.as_mut().unwrap().hud.personal.conditions.clear();
        g.ready = true;
        g.open(Page::Actions);
        assert!(matches!(g.act(escape, 1), crate::game::Effect::None));
    }

    #[test]
    fn inspecting_an_indifferent_creature_requires_confirmation_and_rechecks_identity() {
        let mut v = view();
        let at = Position {
            x: v.feet.x + 1,
            ..v.feet
        };
        let actor = v.actors.iter_mut().find(|a| !a.is_self).unwrap();
        actor.position = at;
        actor.hostile = false;
        let id = actor.id;
        let name = actor.name.clone();
        assert!(controls::tap(&v, at).is_none());
        let mut g = Game {
            view: Some(Box::new(v)),
            ready: true,
            page: Page::Inspect(at),
            ..Game::default()
        };
        let warn = content(&g)
            .rows
            .into_iter()
            .find(|r| r.name == format!("Attack {name}…"))
            .expect("deliberate attack")
            .action
            .unwrap();
        assert!(matches!(g.act(warn, 0), crate::game::Effect::None));
        let choices: Vec<_> = content(&g)
            .rows
            .into_iter()
            .filter(|r| r.action.is_some())
            .collect();
        assert_eq!(choices[0].name, "Leave alone");
        let strike = choices
            .iter()
            .find(|r| r.name == format!("Attack {name}"))
            .unwrap()
            .action
            .clone()
            .unwrap();
        g.view.as_mut().unwrap().actors.retain(|a| a.id != id);
        assert!(matches!(g.act(strike, 1), crate::game::Effect::None));
        assert!(g.ready);
    }

    #[test]
    fn look_under_a_creature_reads_each_disclosed_item_at_its_exact_height() {
        let mut observation = crate::tests::skills::aid();
        let mut other = observation.ground_items[0].clone();
        other.item.id = tor_protocol::ItemTarget::from_digest([64; 32]);
        observation.ground_items.push(other);
        let mut v = crate::tests::observed_view(observation);
        let at = v.items[0].position;
        let actor = v.actors.iter_mut().find(|a| !a.is_self).unwrap();
        actor.hostile = true;
        actor.position = at;
        let mut head = actor.clone();
        head.position.z += 1;
        v.actors.push(head);
        v.items[0].quantity = 3;
        v.items[0].description = "A roll of white linen.".into();
        v.items[1].name = "cloudy potion".into();
        v.items[1].description.clear();
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        g.receive(Box::new(v), 0);
        g.open(Page::Inspect(at));
        let sheet = content(&g);
        let actions: Vec<_> = sheet.rows.iter().filter(|r| r.action.is_some()).collect();
        assert_eq!(actions[0].action, Some(Action::Interact(at)));
        assert_eq!(actions.len(), 3);
        assert_eq!(actions[1].name, "Clean bandage   × 3");
        assert_eq!(actions[2].name, "Cloudy potion");
        assert!(actions[1].detail.contains("On the ground"));
        let read = actions[1].action.clone().unwrap();
        assert!(matches!(g.act(read, 1), Effect::None));
        let item = content(&g);
        assert_eq!(item.name, "On the ground");
        assert!(item.rows.iter().all(|r| r.action.is_none()));
        assert_eq!(item.rows[0].name, "Clean bandage   × 3");
        assert_eq!(item.rows[1].name, "A roll of white linen.");
        g.act(Action::Back, 2);
        assert_eq!(g.page, Page::Inspect(at));

        // Another height still has its own look link, never a duplicate here.
        let v = g.view.as_mut().unwrap();
        v.items[0].position.z += 1;
        v.hud.terminal = true;
        let review = content(&g);
        assert!(!review.rows.iter().any(|r| r.name == "Clean bandage   × 3"));
        let potion = review
            .rows
            .iter()
            .find(|r| r.name == "Cloudy potion")
            .unwrap();
        assert!(matches!(
            g.act(potion.action.clone().unwrap(), 3),
            Effect::None
        ));
        let item = content(&g);
        assert_eq!(item.rows.len(), 1);
        assert_eq!(item.rows[0].name, "Cloudy potion");
        g.view.as_mut().unwrap().items.remove(1);
        let gone = content(&g);
        assert_eq!(gone.rows[0].name, "That item is no longer in view.");
        g.view.as_mut().unwrap().hud.terminal = false;
        let mut changed = view();
        changed.shown.cursor.sequence += 1;
        g.receive(Box::new(changed), 4);
        assert_eq!(g.page, Page::Field);
    }

    #[test]
    fn look_warns_about_traps_under_actors_and_in_memory() {
        let mut v = view();
        let at = v.actors.iter().find(|a| !a.is_self).unwrap().position;
        let mut c = cell(at.x, at.y);
        c.trap = Some(tor_protocol::TrapView {
            id: tor_protocol::TrapTarget::from_digest([63; 32]),
            family: None,
            reachable: true,
        });
        v.visible = vec![c];
        let mut b = crate::board::Board::default();
        b.update(None, &v, 0);
        assert!(inspect(&b, &v, at)
            .rows
            .iter()
            .any(|r| r.name.to_lowercase().contains("trap")));
        v.actors.clear();
        v.visible.clear();
        v.memory.push(
            serde_json::from_value(serde_json::json!({
                "position": at, "key":"snare", "trap":{"family":null}
            }))
            .unwrap(),
        );
        b.update(None, &v, 0);
        let old = inspect(&b, &v, at);
        assert!(old.rows.iter().any(|r| r.name.contains("Remembered trap")));
        assert!(old.rows.iter().all(|r| r.action.is_none()));
    }

    fn inspect_mixed_floor(lit: bool) -> Vec<String> {
        let mut v = view();
        let mut air = cell(2, 3);
        let pos = air.position;
        let mut floor = air.clone();
        floor.position.z = -1;
        floor.wall = true;
        floor.lit = lit;
        floor.visible_faces = 1 << 5;
        floor.face_overrides = vec![FaceOverrideView {
            face: 5,
            style: Some(1),
            ..Default::default()
        }];
        air.style = Some(0);
        v.feet = cell(0, 0).position;
        v.visible = vec![floor, air];
        v.cell_styles = vec![
            AtmosphereView {
                surface: Some("wood".into()),
                ..Default::default()
            },
            AtmosphereView {
                surface: Some("stone.sewer_brick".into()),
                mix: Some(AtmosphereMixView {
                    secondary_surface: "stone.waterworn".into(),
                    secondary_form: None,
                    weight: 38,
                    style: Some("layered".into()),
                }),
                ..Default::default()
            },
        ];
        let mut g = Game::default();
        g.receive(Box::new(v), 0);
        g.open(Page::Inspect(pos));
        content(&g)
            .rows
            .into_iter()
            .filter(|r| r.action.is_none())
            .map(|r| r.name)
            .collect()
    }
    #[test]
    fn supplies_describe_the_stack_and_its_location_without_requiring_pickup() {
        use crate::tests::skills::{aid, picker};
        let mut o = aid();
        let item = o.ground_items[0].item.id;
        let mut g = picker(o.clone());
        let sheet = content(&g);
        assert_eq!(sheet.name, "Bind Wounds");
        assert!(sheet
            .rows
            .iter()
            .all(|r| r.action != Some(Action::UsePackSupplies)));
        assert!(sheet
            .rows
            .iter()
            .any(|r| r.name == "For yourself · Needs 1 Bandage"));
        let row = sheet
            .rows
            .iter()
            .find(|r| r.action == Some(Action::ChooseSupply(item)))
            .unwrap();
        assert_eq!(row.name, "Clean bandage");
        assert_eq!(row.detail, "Choose · Ground · south · Bandage");
        g.act(Action::ChooseSupply(item), 3);
        let sheet = content(&g);
        assert!(sheet
            .rows
            .iter()
            .any(|r| r.action == Some(Action::UseSelectedSupplies)));
        assert!(sheet
            .rows
            .iter()
            .any(|r| r.detail == "Selected · Ground · south · Bandage"));
        o.ground_items[0].reachable = true;
        o.ground_items[0].supply_reachable = false;
        let unavailable = content(&picker(o));
        assert!(unavailable
            .rows
            .iter()
            .all(|r| !matches!(r.action, Some(Action::ChooseSupply(_)))));
    }

    #[test]
    fn a_journal_goal_opens_an_inspection_without_inventing_a_route_or_spending_time() {
        use crate::game::Effect;
        use tor_protocol::{GoalView, UserMessageSegment};
        let mut o = tor_client_common::test_support::observation();
        o.visible_actors.clear();
        let mut goal = cell(-3, 0);
        goal.wall = true;
        o.visible_cells = vec![cell(0, 0), goal.clone()];
        for present in [false, true] {
            o.combat.as_mut().unwrap().goal = Some(GoalView {
                segments: vec![UserMessageSegment::Text("Find the carving.".into())],
                cell: Some(if present {
                    goal.key.clone()
                } else {
                    "secret-key".into()
                }),
            });
            let mut g = Game {
                ready: true,
                ..Game::default()
            };
            g.receive(Box::new(crate::tests::observed_view(o.clone())), 0);
            g.open(Page::Journal);
            let journal = content(&g);
            let link = journal.rows.iter().find(|r| r.name == "Goal location");
            assert!(journal.rows.iter().all(|r| !r.name.contains("secret-key")
                && !r.detail.contains(&goal.key)
                && !r.detail.contains("secret-key")));
            if !present {
                assert!(link.is_none());
                continue;
            }
            let link = link.expect("a known goal can be inspected");
            assert!(link.detail.contains("west"));
            assert!(matches!(
                g.act(link.action.clone().unwrap(), 1),
                Effect::None
            ));
            assert_eq!(g.page, Page::Inspect(goal.position));
            let inspection = content(&g);
            assert!(inspection
                .rows
                .iter()
                .any(|r| r.name.contains("Goal location")));
            assert!(!inspection.rows.iter().any(|r| r.name == "Go here"));
            assert!(g.ready);
        }
    }

    #[test]
    fn journal_keeps_recent_hints_in_plain_language_even_with_saved_events() {
        let mut v = view();
        v.hud.goal = Some("Stand on > and press > to go down.".into());
        v.history = vec!["T:8  A bell rings.".into()];
        let mut g = Game::default();
        g.receive(Box::new(v), 0);
        g.recent
            .push("At the dark east wall: s to Search, then o to open.".to_owned());
        g.open(Page::Journal);
        let mut narrative = |touch| {
            g.touch = touch;
            content(&g)
                .rows
                .into_iter()
                .map(|r| r.name)
                .collect::<Vec<_>>()
                .join(" ")
        };
        let keys = narrative(false);
        let touch = narrative(true);
        assert!(
            keys.contains("Press R") && keys.contains("Page Down"),
            "{keys}"
        );
        assert!(
            touch.contains("Skills") && touch.contains("Descend"),
            "{touch}"
        );
        for text in [keys, touch] {
            assert!(text.contains("A bell rings."));
            assert!(!text.contains('>') && !text.contains("T:8") && !text.contains("s to Search"));
        }
    }
    #[test]
    fn looking_describes_the_surface_painted_underfoot() {
        let prose = inspect_mixed_floor(true);
        assert!(prose.iter().any(|s| s.contains("brick")), "{prose:?}");
        assert!(!prose.iter().any(|s| s.contains("wood")));
    }
    #[test]
    fn awareness_of_a_dark_floor_does_not_reveal_its_material() {
        assert!(inspect_mixed_floor(false).is_empty());
    }
}

#[cfg(test)]
mod personal_tests {
    use super::*;
    use tor_client_common::{test_support, ClientState, Palette};
    use tor_protocol::{Hunger, NutritionView, Observation, Request, StreamContext, StreamId};

    fn dinner(hunger: Hunger, reserve: i32) -> Observation {
        let mut o = test_support::portable_light_observation(false);
        o.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .nutrition = NutritionView::Required {
            reserve,
            maximum: 12,
            hunger,
            fainting: false,
            unit_ticks: 100,
            elapsed: 0,
            starve_at: -3,
        };
        let meal = &mut o.inventory[0];
        meal.class = tor_protocol::ItemClass::Food;
        meal.name = "wrapped meal".into();
        meal.appearance = meal.name.clone();
        meal.identity = "item.food.test".parse().unwrap();
        let i = &mut o.interactions.as_mut().unwrap().inventory[0];
        i.equipped_slot = None;
        i.slot = None;
        i.portable_light = None;
        i.edible = true;
        o
    }

    fn restored(o: Observation, paused: bool) -> (Game, ClientState) {
        let mut snapshot = serde_json::json!({
            "readiness":{"revision":"0","admission":true,"resume":[],"cancel":[]},
            "context":StreamContext{stream:StreamId("restored".into()),epoch:0},
            "actor":o.actor,"branch":"play","cursor":{"sequence":"0","tick":o.tick.to_string()},
            "has_control":true,"intentions":[],"history":{"entries":[],"older_before":null},
            "state":{"snapshot":"restore","wizard_game":false,"revision":"0","observation":o}
        });
        if paused {
            snapshot["intentions"] = serde_json::json!([{
                "actor":o.actor,"branch":"play","phase":"paused","intention":"meal","entry_id":"start"
            }]);
            snapshot["readiness"]["resume"] = serde_json::json!(["meal"]);
        }
        let state = ClientState::from_snapshot(serde_json::from_value(snapshot).unwrap()).unwrap();
        let mut g = Game::default();
        g.receive(Box::new(model::view(&state, &Palette::default())), 0);
        assert!(matches!(g.finish_input(1), Effect::None));
        (g, state)
    }

    #[test]
    fn food_reserve_and_edible_choices_are_visible_before_starvation() {
        let exempt = hero(&crate::tests::view());
        assert!(!exempt.rows.iter().any(|r| r.name.contains("Food reserve")));
        for (hunger, reserve, stage) in [
            (Hunger::Nourished, 8, "Nourished"),
            (Hunger::Hungry, 4, "Hungry"),
            (Hunger::Weak, 2, "Weak"),
            (Hunger::Empty, -1, "Starving"),
        ] {
            let (mut g, _) = restored(dinner(hunger, reserve), false);
            let v = g.view.as_ref().unwrap();
            let meal = v.inventory[0].id;
            let row = hero(v)
                .rows
                .into_iter()
                .find(|r| r.name.contains("Food reserve"))
                .unwrap();
            assert!(row.name.contains(stage) && row.name.contains(&format!("{reserve} / 12")));
            assert!(matches!(g.act(row.action.unwrap(), 2), Effect::None));
            let food = content(&g);
            assert_eq!(food.name, "Food in your pack");
            assert_eq!(food.rows[0].action, Some(Action::Open(Page::Item(meal))));
            assert!(matches!(
                g.act(food.rows[0].action.clone().unwrap(), 3),
                Effect::None
            ));
            assert!(content(&g)
                .rows
                .iter()
                .any(|r| r.action == Some(Action::Use(meal, ItemOperation::Eat))));
        }
    }

    #[test]
    fn restored_meal_is_named_and_requires_an_explicit_resume() {
        let mut o = dinner(Hunger::Hungry, 5);
        o.combat.as_mut().unwrap().preparation_remaining = Some(72);
        o.interactions.as_mut().unwrap().preparation = Some(tor_protocol::PreparationView {
            action: tor_protocol::Action::Eat {
                item: o.inventory[0].id,
            },
            remaining: 72,
            active: false,
        });
        let (mut g, state) = restored(o, true);
        let nearby = actions(g.view.as_deref().unwrap(), &g.loadout);
        let choice = nearby
            .rows
            .iter()
            .find(|r| r.action == Some(Action::Resume))
            .unwrap();
        assert_eq!(choice.name, "Resume eating the wrapped meal");
        assert!(!nearby.rows.iter().any(|r| r.action == Some(Action::Cancel)));
        let Effect::Send(input) = g.act(Action::Resume, 2) else {
            panic!("Resume did nothing")
        };
        let sent = model::request_from(&state, &input.shown, input.command).unwrap();
        assert_eq!(Some(sent), state.resume_intention_request());
        assert!(matches!(g.act(Action::Resume, 3), Effect::None));
    }

    #[test]
    fn recovery_from_a_save_does_not_queue_an_extra_wait() {
        for touch in [false, true] {
            let mut o = test_support::observation();
            o.ready = false;
            o.combat.as_mut().unwrap().recovery_remaining = 37;
            let (mut g, state) = restored(o, false);
            assert!(
                state.can_admit_intention(),
                "A free queue slot is not a finished recovery"
            );
            g.touch = touch;
            let mut frame = Frame::default();
            frame.draw(&mut g, &mut Canvas::new(960, 580), &Picture::title(), 1);
            let recover = frame.buttons.iter().find(|b| b.label == "Recover").unwrap();
            let (x, y) = recover.rect.center();
            let action = if touch {
                frame.hit(&g, x, y, false)
            } else {
                frame.key(&mut g, KeyCode::Space)
            };
            let Effect::Send(input) = g.act(action.unwrap(), 2) else {
                panic!("Missing recovery input")
            };
            assert!(matches!(
                model::request_from(&state, &input.shown, input.command),
                Ok(Request::Continue)
            ));
            let (mut ready, state) = restored(test_support::observation(), false);
            let Effect::Send(input) = ready.act(Action::Wait, 3) else {
                panic!("Missing normal wait")
            };
            assert!(matches!(
                model::request_from(&state, &input.shown, input.command),
                Ok(Request::Command {
                    command: tor_protocol::Command::Act {
                        action: tor_protocol::Action::Wait
                    },
                    ..
                })
            ));
        }
    }
}
