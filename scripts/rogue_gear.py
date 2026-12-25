"""Rogue equipment decisions using disclosed player information."""

from collections import Counter
from collections.abc import Collection, Iterable, Iterator

from rogue_equipment_history import EquipmentHistory as EquipmentHistory, carried_device_report as carried_device_report
from tor_client_bot import Action, EquipmentSlot, Item, ItemUse, Turn, Unequip, UseItem


MELEE_WEAPONS = {"item.weapon.mace", "item.weapon.dagger", "item.weapon.long-sword",
                 "item.weapon.two-handed-sword", "item.weapon.spear"}
IDENTIFY_CATEGORIES = {
    "item.scroll.identify-armor": {"armor"},
    "item.scroll.identify-weapon": {"weapon"},
    "item.scroll.identify-potion": {"potion"},
    "item.scroll.identify-scroll": {"scroll"},
    "item.scroll.identify-wand": {"ring", "wand"},
}
# Public Rogue catalog values. The instance can be cursed or corroded.
BASE_PROTECTION = {
    "item.armor.leather-armor": 1, "item.armor.ring-mail": 2, "item.armor.studded-leather": 2,
    "item.armor.scale-mail": 3, "item.armor.chain-mail": 4, "item.armor.splint-mail": 5,
    "item.armor.banded-mail": 5, "item.armor.plate-mail": 6,
}
# Public Rogue catalog mean base damage (all share 60/40 wind-up and recovery).
BASE_MELEE_DAMAGE = {
    "item.weapon.dagger": 3.5,
    "item.weapon.spear": 4.0,
    "item.weapon.mace": 5.0,
    "item.weapon.long-sword": 7.5,
    "item.weapon.two-handed-sword": 10.0,
}


def offered_item_use(turn: Turn, identity: str, use: ItemUse) -> UseItem | None:
    """Use the first recognized copy for which the player has this action."""
    for item in turn.inventory:
        if item.identity == identity and use in item.uses:
            return UseItem(item, use)
    return None


def _readable_remove_curse_scrolls(turn: Turn) -> Iterator[Item]:
    return (item for item in turn.inventory if item.identity == "item.scroll.remove-curse" and ItemUse.READ in item.uses)


def remove_curse_scroll(turn: Turn) -> UseItem | None:
    scroll = next(_readable_remove_curse_scrolls(turn), None)
    return UseItem(scroll, ItemUse.READ) if scroll else None


def weapon_curse_remedy(turn: Turn, worn: Item) -> UseItem | None:
    """Enchanting a wielded attack weapon also lifts its curse."""
    if cure := remove_curse_scroll(turn):
        return cure
    if worn.weapon_attack or worn.identity in MELEE_WEAPONS or worn.identity == "item.weapon.shortbow":
        return offered_item_use(turn, "item.scroll.enchant-weapon", ItemUse.READ)
    return None


def needs_identification(item: Item, turn: Turn) -> bool:
    if item.identity is None:
        return True
    if item.equipment_identified:
        return False
    recognized_gear = item.category == "armor" or item.identity in MELEE_WEAPONS
    if recognized_gear and not item.known_cursed:
        return True
    if not recognized_gear and item.category != "weapon":
        return False
    if any(slot.occupant and slot.occupant.target == item.target for slot in turn.equipment):
        return True
    return (not item.known_cursed and item.category == "weapon"
            and any(choice.item.target == item.target and choice.slot.kind == "weapon" for choice in turn.equip_choices()))


def identification_target(turn: Turn, candidates: Iterable[Item]) -> Item | None:
    """Prefer larger unidentified stacks, then check a prospective bow or high-tier gear."""
    worn = {slot.occupant.target for slot in turn.equipment if slot.occupant}

    slot = primary_weapon_slot(turn)
    check_bow = (slot is not None and not slot.removal_blocked and slot.occupant is not None
                 and melee_score(slot.occupant) >= 0
                 and any(item.identity == "item.weapon.arrow" for item in turn.inventory)
                 and not any(item.identity == "item.weapon.shortbow" and item.known_cursed is False
                             for item in turn.inventory))

    def rank(item: Item) -> tuple[int, bool, bool, bool, float]:
        units = 1
        if item.identity is None and item.category in {"potion", "scroll", "food"}:
            units = item.quantity
        untested_bow = item.identity == "item.weapon.shortbow" and item.known_cursed is None
        unidentified_ring = item.identity is None and item.category == "ring"
        gear_potential = (
            float(BASE_PROTECTION.get(item.identity or "", 0))
            if item.category == "armor"
            else BASE_MELEE_DAMAGE.get(item.identity or "", 0.0)
        )
        return units, check_bow and untested_bow, unidentified_ring, item.target in worn, gear_potential

    eligible = (item for item in candidates if needs_identification(item, turn))
    return max(eligible, key=rank, default=None)


def identification_categories(scroll: Item) -> Collection[str]:
    if ItemUse.READ not in scroll.uses:
        return ()
    return scroll.identifies or IDENTIFY_CATEGORIES.get(scroll.identity, ())


def choose_growth_or_identification(turn: Turn) -> tuple[UseItem, str] | None:
    """Use the first growth potion or identification scroll with a suitable target."""
    exhausted_categories: set[str] = set()
    for item in turn.inventory:
        if ItemUse.DRINK in item.uses and item.identity in {"item.potion.gain-strength", "item.potion.raise-level"}:
            return UseItem(item, ItemUse.DRINK), "permanent_growth"
        categories = set(identification_categories(item)) - exhausted_categories
        if not categories:
            continue
        if any(target.category in categories and needs_identification(target, turn) for target in turn.inventory):
            return UseItem(item, ItemUse.READ), "identify_gear"
        exhausted_categories.update(categories)
    return None


def _readable_armor_cures(turn: Turn) -> Iterator[Item]:
    """Both remove-curse and enchant-armor lift curses from worn body armor."""
    yield from _readable_remove_curse_scrolls(turn)
    for item in turn.inventory:
        if item.identity == "item.scroll.enchant-armor" and ItemUse.READ in item.uses:
            yield item


def _armor_protection(item: Item, *, account_for_curse: bool = False) -> int | None:
    if item.physical_reduction is not None:
        return item.physical_reduction
    base = BASE_PROTECTION.get(item.identity or "")
    if base is not None and account_for_curse and item.known_cursed is not False:
        return base - 3  # Worst published penalty at birth.
    return base


def choose_armor(turn: Turn, *, depth: int = 1) -> tuple[Action, str] | None:
    candidates = [choice for choice in turn.equip_choices()
                  if choice.slot.kind == "body_armor" and not choice.item.known_cursed]
    if not candidates:
        return None
    cures = list(_readable_armor_cures(turn))
    cure_count = sum(scroll.quantity for scroll in cures)
    can_identify_armor = any("armor" in identification_categories(item) for item in turn.inventory)
    best = None
    best_rank = None
    for choice in candidates:
        slot, item = choice.slot, choice.item
        if slot.removal_blocked and not cures:
            continue
        worn = slot.occupant
        estimated = item.physical_reduction is None or (worn is not None and worn.physical_reduction is None)
        if estimated and can_identify_armor and (needs_identification(item, turn) or (worn and needs_identification(worn, turn))):
            continue
        current = _armor_protection(worn) if worn else 0
        # Unlocking the worn armor consumes a scroll before the replacement can be tried.
        cures_needed = 2 if slot.removal_blocked else 1
        has_cure = cure_count >= cures_needed
        rating = _armor_protection(item, account_for_curse=not has_cure)
        base = BASE_PROTECTION.get(item.identity or "")
        if rating is None or current is None:
            continue
        # Trial unmeasured high-tier armor when upside outweighs curse risk:
        # scale+ when naked (worst-case -3 ties 0 AC), splint/banded (or F6+ chain) over AC <= 2,
        # and plate-mail over AC 3 (worst-case -3 still ties 3 AC).
        worth_gamble = (
            not has_cure
            and not slot.removal_blocked
            and item.physical_reduction is None
            and base is not None
            and (
                (current <= 0 and base >= 3)
                or (current <= 2 and (base >= 5 or (depth >= 6 and base >= 4)))
                or (current == 3 and base >= 6)
            )
        )
        if rating <= current and not worth_gamble:
            continue
        expected_gain = (base - current) if (worth_gamble and base is not None) else (rating - current)
        rank = expected_gain, item.physical_reduction is not None
        if best_rank is None or rank > best_rank:
            best_rank = rank
            best = choice, estimated

    if best is None:
        return None
    choice, estimated = best
    if choice.slot.removal_blocked:
        return UseItem(cures[0], ItemUse.READ), "remove_armor_curse"
    action = Unequip(choice.slot) if choice.slot.occupant else choice
    return action, "try_armor" if estimated else "upgrade_armor"


def reveal_unseen_attacker(turn: Turn) -> Action | None:
    """Use a free sight ring before spending a potion."""
    if turn.has_condition("rogue.blindness") or turn.has_condition("rogue.see_invisible"):
        return None
    sight_ring = "item.ring.ring-see-invisible"
    if any(slot.occupant and slot.occupant.identity == sight_ring for slot in turn.equipment):
        return None
    for choice in turn.equip_choices():
        if choice.item.identity == sight_ring and not choice.item.known_cursed and choice.slot.occupant is None:
            return choice
    return offered_item_use(turn, "item.potion.see-invisible", ItemUse.DRINK)


_HEAVY_DRAIN_RINGS = frozenset({
    "item.ring.ring-regeneration",
    "item.ring.ring-protection",
    "item.ring.ring-add-strength",
    "item.ring.ring-sustain-strength",
    "item.ring.ring-maintain-armor",
    "item.ring.ring-stealth",
})
_UTILITY_HEAVY_DRAIN_RINGS = frozenset({
    "item.ring.ring-sustain-strength",
    "item.ring.ring-maintain-armor",
    "item.ring.ring-stealth",
})
_MODERATE_DRAIN_RINGS = frozenset({
    "item.ring.ring-dexterity",
    "item.ring.ring-increase-damage",
    "item.ring.ring-searching",
})


def _ring_ranks(*preferred: str) -> dict[str, int]:
    order = (
        *preferred,
        "add-strength",
        "sustain-strength",
        "see-invisible",
        "maintain-armor",
        "stealth",
    )
    return {f"item.ring.ring-{name}": len(order) - index for index, name in enumerate(order)}


# Extra Speed shortens both steps and swings, which is what lets footwork stay ahead of a foe's blows.
_NORMAL_RING_RANKS = _ring_ranks("dexterity", "slow-digestion", "protection", "increase-damage", "searching")
_RECOVERY_RING_RANKS = _ring_ranks("regeneration", "dexterity", "slow-digestion", "protection", "increase-damage",
                                   "searching")


def _ring_is_usable(item: Item) -> bool:
    """Reject identified rings whose disclosed potency bonus is zero or negative."""
    if item.known_cursed:
        return False
    if item.equipment_bonus is not None and item.equipment_bonus <= 0:
        return False
    return True


def _wearing_slow_digestion(turn: Turn) -> bool:
    return any(
        slot.kind == "ring" and slot.occupant
        and slot.occupant.identity == "item.ring.ring-slow-digestion"
        for slot in turn.equipment
    )


def _ring_food_affordable(turn: Turn, identity: str | None, *, worn: bool) -> bool:
    """Require a food buffer (with hysteresis) before paying 2x or 1.33x ring hunger burn."""
    nutrition = turn.nutrition
    if identity is None or nutrition is None or _wearing_slow_digestion(turn):
        return True
    meals = sum(item.quantity for item in turn.inventory if ItemUse.EAT in item.uses)
    if identity == "item.ring.ring-regeneration":
        return meals >= 1 and (nutrition.reserve >= 400 if worn else nutrition.reserve >= 600)
    if identity in _UTILITY_HEAVY_DRAIN_RINGS:
        return meals >= (2 if worn else 3)
    if identity in _HEAVY_DRAIN_RINGS:
        if meals >= 2:
            return True
        return meals == 1 and nutrition.reserve >= (600 if worn else 800)
    if identity in _MODERATE_DRAIN_RINGS:
        return meals >= 1 or nutrition.reserve >= (300 if worn else 450)
    return True


def ring_upgrades(turn: Turn, *, can_remove_curse: bool = False) -> dict[str, dict[int, int]]:
    """Positive gains by recognized ring identity and replaceable finger slot."""
    fingers = [slot for slot in turn.equipment if slot.kind == "ring"]
    worn = Counter(slot.occupant.identity for slot in fingers if slot.occupant)
    injured = turn.health is not None and turn.health.current < turn.health.maximum
    has_food = any(ItemUse.EAT in item.uses for item in turn.inventory)
    ranks = _RECOVERY_RING_RANKS if (injured and has_food) else _NORMAL_RING_RANKS
    upgrades: dict[str, dict[int, int]] = {}
    unworn = {
        identity: rank
        for identity, rank in ranks.items()
        if identity not in worn and _ring_food_affordable(turn, identity, worn=False)
    }
    for slot in fingers:
        if slot.removal_blocked and not can_remove_curse:
            continue
        old = slot.occupant.identity if slot.occupant else None
        # Removing a duplicate keeps the same effect on another finger, even if that finger is blocked.
        lost_rank = ranks.get(old, 0) if old and worn[old] == 1 else 0
        if old is not None and not _ring_food_affordable(turn, old, worn=True):
            lost_rank = 0
        for identity, rank in unworn.items():
            if rank > lost_rank:
                upgrades.setdefault(identity, {})[slot.index] = rank - lost_rank
    return upgrades


def choose_ring(turn: Turn) -> tuple[Action, str] | None:
    injured = turn.health is not None and turn.health.current < turn.health.maximum
    has_food = any(ItemUse.EAT in item.uses for item in turn.inventory)
    # Take off a worn regeneration or drain ring once healed or when food is tight.
    for slot in turn.equipment:
        if slot.kind != "ring" or slot.occupant is None or slot.removal_blocked:
            continue
        identity = slot.occupant.identity
        if identity == "item.ring.ring-regeneration" and (not injured or not has_food):
            return Unequip(slot), "conserve_food"
        if not _ring_food_affordable(turn, identity, worn=True):
            return Unequip(slot), "conserve_food"
        if slot.occupant.equipment_bonus is not None and slot.occupant.equipment_bonus <= 0:
            return Unequip(slot), "change_ring"

    choices = [choice for choice in turn.equip_choices() if choice.slot.kind == "ring"
               and choice.item.identity is not None and _ring_is_usable(choice.item)]
    if not choices:
        return None
    cure = remove_curse_scroll(turn)
    upgrades = ring_upgrades(turn, can_remove_curse=cure is not None)
    # Save the scroll whenever an upgrade is available without it.
    best_rank = None
    best = None
    for choice in choices:
        gain = upgrades.get(choice.item.identity, {}).get(choice.slot.index, 0)
        if gain <= 0:
            continue
        bonus = choice.item.equipment_bonus or 0
        rank = not choice.slot.removal_blocked, gain, bonus, choice.slot.occupant is None
        if best_rank is None or rank > best_rank:
            best, best_rank = choice, rank
    if best is None:
        return None
    if best.slot.removal_blocked and cure is not None:
        return cure, "remove_ring_curse"
    if best.slot.occupant:
        return Unequip(best.slot), "change_ring"
    return best, "conserve_food" if best.item.identity == "item.ring.ring-slow-digestion" else "upgrade_equipment"


def primary_weapon_slot(turn: Turn) -> EquipmentSlot | None:
    return next((slot for slot in turn.equipment if slot.kind == "weapon"), None)


def improve_worn_gear(turn: Turn, *, depth: int = 8) -> tuple[Action, str] | None:
    armor = next((s.occupant for s in turn.equipment if s.kind == "body_armor" and s.occupant), None)
    if armor:
        worn_base = BASE_PROTECTION.get(armor.identity or "", 0)
        if (armor.known_protected is False and armor.identity != "item.armor.leather-armor"
                and (worn_base >= 4 or depth >= 8)):
            if protect := offered_item_use(turn, "item.scroll.protect-armor", ItemUse.READ):
                return protect, "protect_armor"
        better_carried = worn_base <= 2 and any(
            choice.slot.kind == "body_armor"
            and not choice.item.known_cursed
            and BASE_PROTECTION.get(choice.item.identity or "", 0) >= 4
            for choice in turn.equip_choices()
        )
        if not better_carried and (enchant := offered_item_use(turn, "item.scroll.enchant-armor", ItemUse.READ)):
            return enchant, "enchant_armor"
    slot = primary_weapon_slot(turn)
    if slot is None or slot.occupant is None or melee_score(slot.occupant) < 0:
        return None
    if scroll := offered_item_use(turn, "item.scroll.enchant-weapon", ItemUse.READ):
        if upgrade := ready_weapon(turn, bow=False):
            return upgrade
        return scroll, "enchant_weapon"
    return None


def melee_score(item: Item) -> float:
    """Rank weapons by accuracy-adjusted damage per tick across wind-up and recovery."""
    if item.category != "weapon" and item.identity not in MELEE_WEAPONS:
        return -1
    if item.identity == "item.weapon.shortbow":
        return -1
    attack = item.weapon_attack
    if attack is None:
        return 0 if item.identity in MELEE_WEAPONS else -1
    accuracy = max(0.1, 1 + attack.accuracy_bonus / 20)
    return accuracy * attack.mean_damage / (attack.wind_up + attack.recovery)


def can_wield_shortbow(turn: Turn) -> bool:
    slot = primary_weapon_slot(turn)
    if slot and slot.occupant and slot.occupant.identity == "item.weapon.shortbow":
        return True
    if slot and slot.removal_blocked:
        return False
    if slot is None:
        # Without a disclosed weapon slot, inventory still informs arrow collection.
        return any(item.identity == "item.weapon.shortbow" and not item.known_cursed for item in turn.inventory)
    return any(choice.slot is slot and choice.item.identity == "item.weapon.shortbow" and not choice.item.known_cursed
               for choice in turn.equip_choices())


def ready_weapon_for_range(turn: Turn, nearest: int, *, closing: bool = False,
                           wants_bow: bool = True) -> tuple[Action, str] | None:
    """With arrows available, hold the bow for distant foes and a melee weapon for near ones.

    A swap takes two actions, in which a foe that is closing covers two or three squares. Swap early enough to
    meet it with a melee weapon in hand, and draw the bow only when there will be time to use it.
    """
    stow, draw = (4, 8) if closing else (2, 5)
    if nearest <= stow:
        return ready_weapon(turn, bow=False)
    if nearest >= draw and wants_bow:
        return ready_weapon(turn, bow=True)
    return None


_TRIAL_MELEE_WEAPONS = frozenset({"item.weapon.long-sword", "item.weapon.two-handed-sword"})


def _weapon_score(
    item: Item,
    turn: Turn,
    *,
    allow_trial: bool,
    can_identify_weapon: bool,
    proven_uncursed: bool = False,
) -> float:
    """Use disclosed attack stats, or conservative catalog estimates for quiet high-tier weapon trials."""
    if item.weapon_attack is not None or item.known_cursed or (not allow_trial and not proven_uncursed):
        return melee_score(item)
    if item.identity not in _TRIAL_MELEE_WEAPONS:
        return melee_score(item)
    base = BASE_MELEE_DAMAGE[item.identity]
    if not proven_uncursed and can_identify_weapon and needs_identification(item, turn):
        return melee_score(item)
    if proven_uncursed or item.known_cursed is False or weapon_curse_remedy(turn, item) is not None:
        return base / 100.0
    # Account for worst-case -3 birth curse when no curse remedy is carried.
    return max(0.0, (base - 3.0) / 100.0)


def ready_weapon(turn: Turn, *, bow: bool) -> tuple[Action, str] | None:
    slot = primary_weapon_slot(turn)
    if slot is None or (slot.removal_blocked and turn.hostiles):
        return None
    worn = slot.occupant
    if worn and melee_score(worn) >= 0 and any(turn.in_contact(foe) for foe in turn.hostiles):
        # Replacing a weapon takes two actions. Keep a usable one while a foe is in contact.
        return None
    allow_trial = not bow and not turn.hostiles
    can_identify_weapon = allow_trial and any("weapon" in identification_categories(item) for item in turn.inventory)

    def rank(item: Item | None, *, is_worn: bool = False) -> tuple[bool, bool, float, bool]:
        if item is None:
            return False, False, -1.0, False
        preferred_bow = bow and item.identity == "item.weapon.shortbow"
        safe_or_worn = preferred_bow and (item is worn or item.known_cursed is False)
        score = _weapon_score(
            item,
            turn,
            allow_trial=allow_trial,
            can_identify_weapon=can_identify_weapon,
            proven_uncursed=is_worn and not slot.removal_blocked,
        )
        return preferred_bow, safe_or_worn, score, score >= 0 and item.weapon_attack is not None

    best_rank = rank(worn, is_worn=True)
    upgrade = None
    for choice in turn.equip_choices():
        if choice.slot is not slot or choice.item.known_cursed:
            continue
        candidate_rank = rank(choice.item)
        if candidate_rank > best_rank:
            best_rank, upgrade = candidate_rank, choice
    if upgrade is None:
        return None
    if slot.removal_blocked:
        if worn and (cure := weapon_curse_remedy(turn, worn)):
            return cure, "remove_weapon_curse"
        return None
    if worn:
        return Unequip(slot), "change_weapon"
    return upgrade, "equip_bow" if upgrade.item.identity == "item.weapon.shortbow" else "equip_melee"
