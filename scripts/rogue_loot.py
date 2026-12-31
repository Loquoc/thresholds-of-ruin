"""Choose reachable Rogue loot and route to more distant supplies."""

from collections import Counter
from collections.abc import Callable, Set
from dataclasses import dataclass, field
from functools import cached_property

from tor_client_bot import Action, CombatReport, FloorMap, GroundItem, Item, RememberedItem, Turn

from rogue_combat import HEALING_POTIONS, recovery_deficit
from rogue_gear import can_wield_shortbow, melee_score, primary_weapon_slot, remove_curse_scroll, ring_upgrades, weapon_curse_remedy
from rogue_retreat import route_around_danger


DETOUR_STOCK = {"potion": 12, "scroll": 12, "wand": 6}
HIGH_VALUE_SUPPLIES = frozenset({
    "item.potion.raise-level",
    "item.potion.gain-strength",
    "item.potion.healing",
    "item.potion.extra-healing",
    "item.potion.haste",
    "item.scroll.enchant-armor",
    "item.scroll.enchant-weapon",
    "item.scroll.remove-curse",
    "item.scroll.scare-monster",
    "item.scroll.teleportation",
    "item.scroll.magic-mapping",
    "item.scroll.identify-armor",
    "item.scroll.identify-weapon",
    "item.scroll.identify-potion",
    "item.scroll.identify-scroll",
    "item.scroll.identify-wand",
})
LOOT_CLASSES = {"amulet", "armor", "coin", "food", "potion", "ring", "scroll", "tool", "wand", "weapon"}
HEALING_RESERVE_PER_KIND = 2
NEARBY_ARROW_STEPS = 6


def useful_loot(item: Item) -> bool:
    return item.category in LOOT_CLASSES or item.identity == "item.misc.clean-bandage"


def guarded_supply_cells(turn: Turn) -> set[str]:
    """Locate useful ground items within one square of any part of a visible hostile."""
    if not turn.hostiles:
        return set()
    piles = {ground.cell.key: ground.offset for ground in turn.ground_items
             if ground.cell is not None and useful_loot(ground.item)}
    guards = {offset for foe in turn.hostiles for offset in foe.cells}
    return {
        key for key, (x, y, z) in piles.items()
        if any(abs(x - gx) <= 1 and abs(y - gy) <= 1 and abs(z - gz) <= 1 for gx, gy, gz in guards)
    }


def usable_melee_weapon(item: Item) -> bool:
    return not item.known_cursed and melee_score(item) >= 0


class CarriedLoot:
    """Stack quantities and usable equipment relevant to pickup and route choices."""

    def __init__(self, turn: Turn):
        self._turn = turn
        self.by_identity: Counter[str | None] = Counter()
        self.by_category: Counter[str] = Counter()
        self.usable_gear: set[str] = set()
        for item in turn.inventory:
            self.by_identity[item.identity] += item.quantity
            self.by_category[item.category] += item.quantity
            if item.category in {"armor", "ring"} and item.identity is not None and not item.known_cursed:
                self.usable_gear.add(item.identity)

    @cached_property
    def _needs_melee_weapon(self) -> bool:
        if any(usable_melee_weapon(item) for item in self._turn.inventory):
            return False
        slot = primary_weapon_slot(self._turn)
        if slot is None or not slot.removal_blocked:
            return True
        # A locked melee weapon still works. Switching from a locked bow requires a quiet turn and a cure.
        return (slot.occupant is not None and melee_score(slot.occupant) < 0
                and not self._turn.hostiles and weapon_curse_remedy(self._turn, slot.occupant) is not None)

    def wants_first_melee_weapon(self, item: Item) -> bool:
        return usable_melee_weapon(item) and self._needs_melee_weapon

    @cached_property
    def _wanted_rings(self) -> set[str]:
        can_remove_curse = remove_curse_scroll(self._turn) is not None
        return ring_upgrades(self._turn, can_remove_curse=can_remove_curse).keys() - self.usable_gear

    @cached_property
    def _wants_spare_armor(self) -> bool:
        locked = any(slot.kind == "body_armor" and slot.removal_blocked for slot in self._turn.equipment)
        if locked and remove_curse_scroll(self._turn) is None:
            return False
        return not any(
            choice.slot.kind == "body_armor" and not choice.item.known_cursed
            and choice.item.physical_reduction is None
            for choice in self._turn.equip_choices()
        )

    def needs_supply(self, item: Item) -> bool:
        if self.wants_first_melee_weapon(item):
            return True
        if item.identity in HIGH_VALUE_SUPPLIES:
            return True
        if (item.identity in {"item.weapon.long-sword", "item.weapon.two-handed-sword"}
                and self.by_identity[item.identity] == 0 and not item.known_cursed):
            slot = primary_weapon_slot(self._turn)
            if slot is None or not slot.removal_blocked:
                return True
            if (slot.occupant is not None and not self._turn.hostiles
                    and weapon_curse_remedy(self._turn, slot.occupant) is not None):
                return True
        if item.category == "armor":
            return item.identity not in self.usable_gear and self._wants_spare_armor
        if item.category == "ring":
            return not item.known_cursed and (item.identity is None or item.identity in self._wanted_rings)
        return self.by_category[item.category] < DETOUR_STOCK.get(item.category, 0)

    def healing_reserve_gain(self, item: Item) -> int:
        """Number of missing reserve doses this stack can supply."""
        if item.identity not in HEALING_POTIONS:
            return 0
        missing = HEALING_RESERVE_PER_KIND - self.by_identity[item.identity]
        return max(0, min(item.quantity, missing))

    def needs_weapon_detour(self, item: Item, *, returning: bool, seek_arrows: bool) -> bool:
        identity = item.identity
        count = self.by_identity[identity]
        if returning:
            return seek_arrows and identity == "item.weapon.arrow" and count < 8
        return ((identity == "item.weapon.dart" and count < 12)
                or (identity == "item.weapon.shuriken" and count < 8)
                or (identity == "item.weapon.spear" and count == 0))


def preferred_pickup(turn: Turn, ground_items: tuple[GroundItem, ...], *, objective: str,
                     returning: bool) -> Item | None:
    """Prioritize the objective, missing healing doses, and a first melee weapon. Ties keep ground order."""
    useful = []
    for ground in ground_items:
        if not ground.reachable:
            continue
        item = ground.item
        if item.identity == objective:
            if not returning:
                return item
            if item.category == "amulet":
                continue
        if useful_loot(item):
            useful.append(item)

    if not useful:
        return None
    if turn.hostiles:
        health = turn.health
        if health is None or recovery_deficit(health) or any(turn.in_contact(foe) for foe in turn.hostiles):
            return None
    if len(useful) == 1:
        return useful[0]
    carried = CarriedLoot(turn)
    return max(useful, key=lambda item: (carried.healing_reserve_gain(item),
                                         carried.wants_first_melee_weapon(item)))


# Arrows stay with a guard that has interrupted their recovery this often, until it dies.
MAX_ARROW_INTERRUPTIONS = 3


@dataclass
class ArrowRecovery:
    """Remember which arrow pile a hostile interrupted on an admitted trip."""

    proposed: str | None = None
    pursuing: str | None = None
    guards: dict[str, set[str]] = field(default_factory=dict)
    interruptions: Counter[tuple[str, str]] = field(default_factory=Counter)

    def admitted(self, reason: str | None) -> None:
        self.pursuing = self.proposed if reason in {"recover_arrows", "seek_item"} else None
        self.proposed = None

    def observe(self, turn: Turn, combat: CombatReport) -> None:
        if self.pursuing is not None and turn.hostiles:
            self.guards[self.pursuing] = {foe.target for foe in turn.hostiles}
            self.interruptions.update((self.pursuing, foe.target) for foe in turn.hostiles)
            self.pursuing = None
        if not self.guards:
            return
        deaths = {event.get("actor") for event in combat.records() if event.get("type") == "died"}
        if deaths:
            for key, guards in list(self.guards.items()):
                guards.difference_update(deaths)
                if not guards:
                    del self.guards[key]
        if not turn.hostiles:
            for ground in turn.ground_items:
                # A guard hidden by darkness is still there if it has interrupted this trip before.
                if (ground.cell and ground.item.identity == "item.weapon.arrow" and max(map(abs, ground.offset)) <= 3
                        and all(self.interruptions[ground.cell.key, guard] < MAX_ARROW_INTERRUPTIONS
                                for guard in self.guards.get(ground.cell.key, ()))):
                    self.guards.pop(ground.cell.key, None)

    def approach(self, turn: Turn, memory: FloorMap, arrows: set[str], avoid: Set[str],
                 max_steps: int | None = None) -> tuple[Action, str] | None:
        route = memory.route_avoiding_traps(turn, arrows, avoid=avoid, max_steps=max_steps)
        if route is None:
            return None
        step, self.proposed = route
        return step, "recover_arrows"


@dataclass
class LootGoals:
    essential: set[str] = field(default_factory=set)
    weapons: set[str] = field(default_factory=set)
    nearby: set[str] = field(default_factory=set)
    supplies: set[str] = field(default_factory=set)
    recover_arrows: bool = False

    @property
    def wanted(self) -> set[str]:
        """All destinations worth a long detour when a clear route exists."""
        return self.essential | self.weapons


def remembered_item_destinations(turn: Turn, memory: FloorMap, matches: Callable[[RememberedItem], bool]) -> set[str]:
    """Pickup handles the current square. Only other squares can be route destinations."""
    goals = memory.cells_with_item(matches)
    if turn.cell is not None:
        goals.discard(turn.cell.key)
    return goals


def loot_goals(turn: Turn, ground_items: tuple[GroundItem, ...], *, returning: bool,
               objective: str, guarded: Set[str], blocked_arrows: Set[str]) -> LootGoals:
    goals = LootGoals()
    if turn.has_condition("rogue.levitation"):
        return goals
    seek_arrows = not turn.hostiles and can_wield_shortbow(turn)
    goals.recover_arrows = seek_arrows

    distant_items = [ground for ground in ground_items if not ground.reachable and ground.cell is not None
                     and ground.cell != turn.cell]
    if not distant_items:
        return goals
    carried = CarriedLoot(turn)
    for ground in distant_items:
        item = ground.item
        key = ground.cell.key
        if item.identity == "item.weapon.arrow" and key in blocked_arrows:
            continue
        if (item.category == "food" or (not returning and item.identity == objective)
                or carried.healing_reserve_gain(item) > 0):
            goals.essential.add(key)
        elif key not in guarded and carried.needs_weapon_detour(item, returning=returning, seek_arrows=seek_arrows):
            goals.weapons.add(key)
        if returning or turn.hostiles or key in guarded or item.identity in HEALING_POTIONS:
            continue
        # A bowless player may collect nearby ammunition for later. A carried but
        # unusable bow already ruled out the dedicated arrow route this turn.
        if item.identity == "item.weapon.arrow" and carried.by_identity["item.weapon.shortbow"] and not seek_arrows:
            continue
        if useful_loot(item) and not turn.cell.stairs_down:
            goals.nearby.add(key)
        if carried.needs_supply(item):
            goals.supplies.add(key)
    return goals


def route_to_loot(turn: Turn, memory: FloorMap, goals: LootGoals, danger: Set[str], *,
                  guarded: Set[str], recovery: ArrowRecovery) -> tuple[Action, str] | None:
    avoid = danger | guarded
    recovery.proposed = None
    remembered = set()
    if goals.recover_arrows:
        remembered = remembered_item_destinations(turn, memory, lambda item: item.identity == "item.weapon.arrow")
    arrows = remembered - guarded - recovery.guards.keys()
    if goals.weapons and (route := memory.route_avoiding_traps(turn, goals.wanted, avoid=avoid)):
        step, goal = route
        if goal in arrows:
            recovery.proposed = goal
        return step, "seek_item"
    if goals.essential and (action := route_around_danger(turn, memory, goals.essential, avoid)):
        return action, "seek_item"
    # Collect nearby supplies before setting out for distant ammunition.
    if arrows and (goals.nearby or goals.supplies):
        if trip := recovery.approach(turn, memory, arrows, avoid, max_steps=NEARBY_ARROW_STEPS):
            return trip
    on_down_stair = turn.cell is not None and turn.cell.stairs_down
    nearby_steps = 2 if on_down_stair else 6
    supply_steps = 3 if on_down_stair else 10
    if goals.nearby and (action := memory.toward_avoiding_traps(turn, goals.nearby, avoid=avoid, max_steps=nearby_steps)):
        return action, "seek_supplies"
    if goals.supplies and (action := memory.toward_avoiding_traps(turn, goals.supplies, avoid=avoid, max_steps=supply_steps)):
        return action, "seek_supplies"
    if arrows:
        # Several spent arrows can lie beyond the same guard. While an
        # interrupted pile remains on this floor, try only nearby alternatives.
        guarded_pile = not remembered.isdisjoint(recovery.guards)
        return recovery.approach(turn, memory, arrows, avoid,
                                 max_steps=NEARBY_ARROW_STEPS if guarded_pile else None)
    return None
