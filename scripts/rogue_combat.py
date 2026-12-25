"""Rogue combat decisions and evidence used to interpret encounters."""

from __future__ import annotations

from collections import Counter
from collections.abc import Callable, Iterable, Iterator
from dataclasses import dataclass, field, replace
from enum import StrEnum
from typing import TYPE_CHECKING, NamedTuple

if TYPE_CHECKING:
    from tor_client_bot import Creature, Device, Health, IncomingAbility, Item, OutgoingAbility, Shot, Turn, UseAbility


SELF_DAMAGE_ABILITIES = {"rogue.wand_fire", "rogue.wand_cold", "rogue.wand_lightning", "rogue.breath_weapon"}


HEALING_POTIONS = {"item.potion.healing", "item.potion.extra-healing"}


def choose_healing_potion(turn: Turn, *, two_hit_threat: bool) -> Item | None:
    """Reserve extra healing for hallucination or a threat that can kill within two rounds."""
    from tor_client_bot import ItemUse

    doses = (item for item in turn.inventory if item.identity in HEALING_POTIONS and ItemUse.DRINK in item.uses)
    if two_hit_threat or turn.has_condition("rogue.hallucinating"):
        preferred = "item.potion.extra-healing"
    else:
        preferred = "item.potion.healing"
    return max(doses, key=lambda item: item.identity == preferred, default=None)


def below_half_health(health: Health | None) -> bool:
    return health is not None and health.current * 2 < health.maximum


def recovery_deficit(health: Health) -> int:
    """Hit points needed to reach four fifths of maximum health, rounded up."""
    target = (4 * health.maximum + 4) // 5
    return max(0, target - health.current)


def includes_self_damage(outgoing: tuple[OutgoingAbility, ...], player: str | None) -> bool:
    """Whether the player's own ability could account for the observed health loss."""
    from tor_client_bot import AbilityOutcome

    return player is not None and any(
        effect.target == player and effect.ability in SELF_DAMAGE_ABILITIES and effect.outcome is AbilityOutcome.APPLIED
        for effect in outgoing
    )


def witnessed_unseen_attack(incoming: tuple[IncomingAbility, ...], hostiles: tuple[Creature, ...],
                            *, injured: bool) -> bool:
    """An unseen miss or hostile caster is direct evidence. Injury alone needs an unambiguous source."""
    from tor_client_bot import AbilityOutcome

    unseen_applied = False
    other_applied = False
    for event in incoming:
        if event.unseen:
            if event.outcome is AbilityOutcome.MISS or any(foe.target == event.caster for foe in hostiles):
                return True
            if event.outcome is AbilityOutcome.APPLIED:
                unseen_applied = True
        elif event.outcome is AbilityOutcome.APPLIED:
            other_applied = True
    return injured and unseen_applied and not other_applied


def sole_applied_attacker(incoming: tuple[IncomingAbility, ...]) -> str | None:
    """Attribute an injury only when every applied hit came from one known source."""
    from tor_client_bot import AbilityOutcome

    sources = {event.caster for event in incoming if event.outcome is AbilityOutcome.APPLIED}
    return sources.pop() if len(sources) == 1 else None


class PolymorphState(StrEnum):
    ATTEMPTED = "attempted"
    RESISTED = "resisted"
    RETRIED = "retried"


@dataclass
class PolymorphHistory:
    """Track the cast and single permitted retry separately for each opponent."""

    by_target: dict[str, PolymorphState] = field(default_factory=dict)

    def admitted(self, targets: Iterable[str]) -> None:
        for target in targets:
            if self.by_target.get(target) is PolymorphState.RESISTED:
                self.by_target[target] = PolymorphState.RETRIED
            else:
                self.by_target.setdefault(target, PolymorphState.ATTEMPTED)

    def observe(self, outgoing: tuple[OutgoingAbility, ...]) -> None:
        from tor_client_bot import AbilityOutcome

        for effect in outgoing:
            if effect.ability != "rogue.wand_polymorph" or effect.outcome is not AbilityOutcome.UNAFFECTED:
                continue
            target = effect.target
            if target is not None and self.by_target.get(target) is PolymorphState.ATTEMPTED:
                self.by_target[target] = PolymorphState.RESISTED

    def permits_cast(self, turn: Turn, foe: Creature, device: Device, lethal: bool) -> bool:
        from tor_client_bot import Injury

        if not lethal or foe.injury is not Injury.HEALTHY:
            return False
        state = self.by_target.get(foe.target)
        if state is None:
            return True
        if state is not PolymorphState.RESISTED:
            return False
        # A witnessed resistance permits one retry with a measured charge and no other foe in contact.
        return device.charges is not None and not any(
            other.target != foe.target and turn.in_contact(other) for other in turn.hostiles
        )

@dataclass
class MeleeExposure:
    """Visible foes in reach of a square and their combined estimated damage."""

    foes: list[Creature]
    damage: int

    def threatens(self, health: Health | None, *, rounds: int) -> bool:
        return health is not None and self.damage * rounds >= health.current

    def needs_healing(self, health: Health | None) -> bool:
        """Heal below half health, below three quarters when surrounded, or before a predicted lethal hit."""
        if health is None:
            return False
        surrounded = len(self.foes) >= 2
        return (below_half_health(health) or self.threatens(health, rounds=1)
                or (surrounded and health.current * 4 < health.maximum * 3))

    def healing_potion(self, turn: Turn) -> Item | None:
        """For a minor injury, spend a dose only if it also treats an active condition."""
        health = turn.health
        injured = health is not None and health.current < health.maximum
        if self.needs_healing(health) or (injured and turn.has_condition("rogue.blindness")):
            return choose_healing_potion(turn, two_hit_threat=self.threatens(health, rounds=2))
        if injured and turn.has_condition("rogue.hallucinating"):
            dose = choose_healing_potion(turn, two_hit_threat=False)
            if dose is not None and dose.identity == "item.potion.extra-healing":
                return dose
        return None


@dataclass(frozen=True, slots=True)
class SpeciesThreat:
    """Public Rogue catalog combat profile (melee strikes, high-typical burst, speed)."""

    strikes: int
    burst: int
    speed: int = 1
    heavy: bool = False
    quick: bool = False  # answers a blow with a short wind-up and a long recovery


# Public Rogue catalog profiles derived from scenarios/rogue/catalog/creatures.toml.
# Physical armor reduction applies once per strike.
SPECIES_THREAT: dict[str, SpeciesThreat] = {
    "emu": SpeciesThreat(1, 4, speed=2),
    "bat": SpeciesThreat(1, 4, speed=5, quick=True),
    "snake": SpeciesThreat(1, 5, speed=2),
    "kestrel": SpeciesThreat(1, 5, speed=5),
    "zombie": SpeciesThreat(1, 9, speed=2),
    "rattlesnake": SpeciesThreat(1, 7, speed=5),
    "wraith": SpeciesThreat(1, 8, speed=2, quick=True),
    "orc": SpeciesThreat(1, 9, speed=2),
    "hobgoblin": SpeciesThreat(1, 9, speed=2),
    "vampire": SpeciesThreat(1, 12, speed=2, heavy=True),
    "quagga": SpeciesThreat(2, 12, speed=2),
    "yeti": SpeciesThreat(2, 16, speed=2, quick=True),
    "xeroc": SpeciesThreat(1, 18, speed=2, quick=True),
    "phantom": SpeciesThreat(1, 18, speed=3, quick=True),
    "centaur": SpeciesThreat(2, 14, speed=2, quick=True),
    "griffin": SpeciesThreat(1, 22, speed=2, heavy=True),
    "jabberwock": SpeciesThreat(1, 28, speed=2, heavy=True, quick=True),
    "troll": SpeciesThreat(2, 25, speed=2, heavy=True),
    "black unicorn": SpeciesThreat(2, 31, speed=3, heavy=True),
    "dragon": SpeciesThreat(2, 42, speed=2, heavy=True),
    "medusa": SpeciesThreat(2, 31, speed=2, heavy=True),
    # Non-damaging or utility specials (speed still informs pursuit geometry).
    "ice monster": SpeciesThreat(0, 0, speed=2, quick=True),
    "venus flytrap": SpeciesThreat(0, 0, speed=0),
    "aquator": SpeciesThreat(0, 0, speed=2),
    "nymph": SpeciesThreat(0, 0, speed=2, quick=True),
    "leprechaun": SpeciesThreat(1, 4, speed=3, quick=True),
}


class MeleeProfile(NamedTuple):
    """Published hit dice, natural strike dice and the cost of a landed special effect in lost Health."""

    hit_dice: int
    strikes: tuple[tuple[int, int], ...]
    special: float = 0
    health_die: int = 8
    attack: int = 0  # attribute plus rank, which joins the check and the damage of every strike


# Hit dice and strikes come from scenarios/rogue/catalog. test_rogue_tactics checks that they still match.
MELEE_PROFILES: dict[str, MeleeProfile] = {
    "emu": MeleeProfile(1, ((1, 2),), attack=2),
    "bat": MeleeProfile(1, ((1, 2),), attack=2),
    "snake": MeleeProfile(1, ((1, 3),), attack=2),
    "kestrel": MeleeProfile(1, ((1, 4),), attack=2),
    "ice monster": MeleeProfile(1, (), special=6),
    "rattlesnake": MeleeProfile(2, ((1, 6),), attack=2, special=5),
    "hobgoblin": MeleeProfile(1, ((1, 8),), attack=2),
    "zombie": MeleeProfile(2, ((1, 8),), attack=2, health_die=12),
    "orc": MeleeProfile(1, ((1, 8),), attack=2),
    "quagga": MeleeProfile(3, ((1, 5), (1, 5)), attack=2),
    "leprechaun": MeleeProfile(4, ((1, 2),), attack=2, special=2, health_die=6),
    "nymph": MeleeProfile(3, (), special=6, health_die=6),
    "yeti": MeleeProfile(5, ((1, 6), (1, 6)), attack=3),
    "centaur": MeleeProfile(5, ((1, 5), (1, 5)), attack=3),
    "wraith": MeleeProfile(5, ((1, 6),), attack=3, special=10, health_die=12),
    "aquator": MeleeProfile(7, (), special=8),
    "troll": MeleeProfile(8, ((1, 8), (2, 6)), attack=4),
    "black unicorn": MeleeProfile(8, ((1, 9), (2, 9)), attack=4, health_die=10),
    "xeroc": MeleeProfile(10, ((4, 4),), attack=4),
    "vampire": MeleeProfile(8, ((1, 10),), attack=4, special=10, health_die=12),
    "medusa": MeleeProfile(12, ((3, 4), (2, 5)), attack=6),
    "phantom": MeleeProfile(8, ((4, 4),), attack=4, health_die=12),
    "venus flytrap": MeleeProfile(10, (), special=6),
    "dragon": MeleeProfile(10, ((1, 8), (3, 10)), attack=5, health_die=12),
    "griffin": MeleeProfile(17, ((3, 5),), attack=9, health_die=10),
    "jabberwock": MeleeProfile(18, ((2, 12),), attack=8),
}
STRIKE_CHANCE = 0.55


@dataclass
class OpponentHistory:
    """Highest health loss attributed to each attacker, AC-aware catalog priors, and draining effects."""

    damage_by_target: Counter[str] = field(default_factory=Counter)
    damage_by_name: Counter[str] = field(default_factory=Counter)
    draining_names: set[str] = field(default_factory=set)
    draining_targets: set[str] = field(default_factory=set)
    player_armor: int = 0
    hallucinating: bool = False

    def observe_player(self, turn: Turn) -> None:
        """Update armor mitigation and hallucination state from disclosed player equipment."""
        from rogue_gear import BASE_PROTECTION

        self.hallucinating = turn.has_condition("rogue.hallucinating")
        total = 0
        for slot in turn.equipment:
            item = slot.occupant
            if item is None:
                continue
            if slot.kind == "body_armor":
                if item.physical_reduction is not None:
                    total += item.physical_reduction
                elif item.identity is not None:
                    base = BASE_PROTECTION.get(item.identity, 0)
                    total += base if item.known_cursed is False else max(0, base - 1)
            elif slot.kind == "ring" and item.identity == "item.ring.ring-protection":
                if item.equipment_bonus is not None:
                    total += item.equipment_bonus
                elif item.known_cursed is False:
                    total += 1
        self.player_armor = max(0, total)

    def record_injury(self, hostiles: tuple[Creature, ...], incoming: tuple[IncomingAbility, ...],
                      health_loss: int, *, lasting_injury: bool) -> None:
        if health_loss <= 0 and not lasting_injury:
            return
        source = sole_applied_attacker(incoming)
        if source is None:
            return
        if health_loss > 0:
            self.damage_by_target[source] = max(health_loss, self.damage_by_target[source])
        if lasting_injury:
            self.draining_targets.add(source)
        if self.hallucinating:
            return
        for foe in hostiles:
            if foe.target == source:
                if health_loss > 0:
                    self.damage_by_name[foe.name] = max(health_loss, self.damage_by_name[foe.name])
                if lasting_injury:
                    self.draining_names.add(foe.name)
                return

    def observed_damage(self, foe: Creature) -> int:
        if self.hallucinating:
            return self.damage_by_target[foe.target]
        return max(self.damage_by_target[foe.target], self.damage_by_name[foe.name])

    def prior_damage(self, foe: Creature) -> int:
        if self.hallucinating:
            return 0
        profile = SPECIES_THREAT.get(foe.name.casefold())
        # Focus pre-hit priors on multi-strike or heavy/high-burst species so early F1-F5
        # enemies (emu/bat/snake/orc/hobgoblin/wraith) are fought cleanly for XP.
        if profile is None or (profile.strikes < 2 and not profile.heavy and profile.burst < 11):
            return 0
        return max(1, profile.burst - profile.strikes * self.player_armor)

    def damage_estimate(self, foe: Creature) -> int:
        observed = self.observed_damage(foe)
        profile = SPECIES_THREAT.get(foe.name.casefold())
        if observed > 0 and (profile is None or profile.strikes <= 1):
            return observed
        return max(observed, self.prior_damage(foe))

    def can_wound(self, foe: Creature) -> bool:
        """Whether this foe's blows take Health, before any has landed. An unknown species is assumed to."""
        profile = SPECIES_THREAT.get(foe.name.casefold())
        return profile is None or profile.strikes > 0 or self.observed_damage(foe) > 0

    def expected_harm(self, foe: Creature, *, depth: int) -> float:
        """Average Health lost to one natural attack sequence. Depth stands in for an unknown species."""
        profile = None if self.hallucinating else MELEE_PROFILES.get(foe.name.casefold())
        if profile is None:
            return max(2.0, 0.4 * depth)
        blows = (max(0.5, count * (sides + 1) / 2 + profile.attack - self.player_armor) for count, sides in profile.strikes)
        return STRIKE_CHANCE * (sum(blows) + profile.special)

    def attacks_to_kill(self, foe: Creature, hit_chance: float, *, depth: int) -> float:
        """Expected swings to finish a foe, from its published hit dice and visible wounds.

        The first Hit Die is maximum, later ones average, and Strength adds about two. A mace blow
        averages six plus Strength and a Heavy Weaponry rank that grows with the levels a depth
        implies. The arena encounter study measures the same counts within about a blow.
        """
        from tor_client_bot import Injury

        profile = None if self.hallucinating else MELEE_PROFILES.get(foe.name.casefold())
        hit_dice, die = (profile.hit_dice, profile.health_die) if profile is not None else (1 + depth / 3, 8)
        health = die + (hit_dice - 1) * (die + 1) / 2 + 2
        remaining = {Injury.WOUNDED: 0.75, Injury.BADLY_WOUNDED: 0.45, Injury.NEAR_DEATH: 0.2}.get(foe.injury, 1.0)
        blow = 10 + min(3, depth // 7)
        return max(1.0, (0.4 + health / blow) * remaining) / hit_chance

    @staticmethod
    def species_speed(foe: Creature) -> int:
        profile = SPECIES_THREAT.get(foe.name.casefold())
        return profile.speed if profile is not None else 1

    @staticmethod
    def species_timing(foe: Creature):
        from rogue_tactics import timing_for_speed

        profile = SPECIES_THREAT.get(foe.name.casefold(), SpeciesThreat(1, 0))
        return timing_for_speed(profile.speed, quick=profile.quick)

    @staticmethod
    def is_heavy_threat(foe: Creature) -> bool:
        profile = SPECIES_THREAT.get(foe.name.casefold())
        return bool(profile and profile.heavy)

    def is_rust_threat(self, turn: Turn, foe: Creature) -> bool:
        """True when an Aquator threatens unprotected metal body armor with AC >= 2."""
        if self.hallucinating or foe.name.casefold() != "aquator":
            return False
        armor = next((s.occupant for s in turn.equipment if s.kind == "body_armor" and s.occupant), None)
        if armor is None or armor.identity == "item.armor.leather-armor" or armor.known_protected is True:
            return False
        ac = armor.physical_reduction if armor.physical_reduction is not None else 2
        return ac >= 2

    def melee_exposure(self, turn: Turn, offset: tuple[int, int, int] = (0, 0, 0)) -> MeleeExposure:
        foes = [foe for foe in turn.hostiles if turn.in_contact(foe, from_offset=offset)]
        return MeleeExposure(foes, sum(self.damage_estimate(foe) for foe in foes))

    def is_drainer(self, foe: Creature) -> bool:
        if self.hallucinating:
            return foe.target in self.draining_targets
        return foe.target in self.draining_targets or foe.name in self.draining_names

    def nearby_drainer(self, turn: Turn, foe: Creature) -> bool:
        # Allow one closing step before a creature can strike in contact.
        return self.is_drainer(foe) and turn.distance_to(foe) <= 2


def preceding_attack(events_before_death: Iterable[object], actor: str) -> str | None:
    """Read newest first. Only the dying actor's interruptions can follow the attack."""
    for event in events_before_death:
        if not isinstance(event, dict):
            return None
        kind = event.get("type")
        if kind == "interrupted" and event.get("actor") == actor:
            continue
        if (kind not in ("ability", "unseen_ability") or event.get("target") != actor
                or event.get("outcome") != "applied"):
            return None
        self_inflicted = event.get("caster") == actor
        if kind == "unseen_ability" and not self_inflicted:
            return "unseen_ability"
        detail = event.get("ability")
        ability = detail.get("id") if isinstance(detail, dict) else None
        if not isinstance(ability, str):
            ability = None
        if self_inflicted and ability not in SELF_DAMAGE_ABILITIES:
            return None
        return ability or "unidentified_ability"
    return None


def _sole_death_victim(history: Iterable[object]) -> str | None:
    """Older reports omit the player target. Infer it only if every death names the same actor."""
    victim = None
    for event in history:
        if not isinstance(event, dict) or event.get("type") != "died":
            continue
        actor = event.get("actor")
        if not isinstance(actor, str) or (victim is not None and actor != victim):
            return None
        victim = actor
    return victim


def combat_death_cause(history: object, player: object) -> str | None:
    """Use the player's death event and its immediately preceding combat evidence."""
    if not isinstance(history, (list, tuple)):
        return None
    if player is None:
        player = _sole_death_victim(history)
    if not isinstance(player, str):
        return None

    events = reversed(history)
    for event in events:
        if isinstance(event, dict) and event.get("type") == "died" and event.get("actor") == player:
            cause = event.get("cause")
            if cause == "starvation":
                return cause
            return preceding_attack(events, player) or (cause if isinstance(cause, str) else None)
    return None


def horizontal_push_direction(turn: Turn, foe: Creature) -> tuple[int, int] | None:
    """Return the push direction when every shared cell face points the same way."""
    directions = set()
    for sx, sy, sz in turn.body:
        for x, y, z in foe.cells:
            dx, dy, dz = x - sx, y - sy, z - sz
            if abs(dx) + abs(dy) + abs(dz) == 1:
                directions.add((dx, dy, dz))
    if len(directions) != 1:
        return None
    (dx, dy, dz), = directions
    return (dx, dy) if dz == 0 else None


def has_push_space(turn: Turn, foe: Creature) -> bool:
    """Can the foe's whole body land one cell beyond its current position?"""
    direction = horizontal_push_direction(turn, foe)
    if direction is None:
        return False
    dx, dy = direction
    landing = {(x + dx, y + dy, z) for x, y, z in foe.cells}
    for position in landing:
        cell = turn.cell_at(position)
        if cell is None or cell.wall or (cell.door and not cell.door.open):
            return False
    if not landing.isdisjoint(turn.body):
        return False
    return all(landing.isdisjoint(creature.cells) for creature in turn.creatures if creature.target != foe.target)


class MeleeRank(NamedTuple):
    """Higher fields win in order. Equal ranks preserve the observed target order."""

    injury_priority: int
    opens_exit: bool
    negative_distance: int
    estimated_damage: int
    damage_from_this_foe: int


def ranked_melee_targets(turn: Turn, opponents: OpponentHistory,
                       blocks_usable_exit: Callable[[Creature], bool]) -> list[Creature]:
    """Order visible foes before checking which attacks the turn offers."""
    from tor_client_bot import Injury

    injury_priority = {
        Injury.NEAR_DEATH: 3,
        Injury.BADLY_WOUNDED: 2,
        Injury.WOUNDED: 1,
    }

    def rank(foe: Creature) -> MeleeRank:
        return MeleeRank(
            injury_priority=injury_priority.get(foe.injury, 0),
            opens_exit=blocks_usable_exit(foe),
            negative_distance=-turn.distance_to(foe),
            estimated_damage=opponents.damage_estimate(foe),
            damage_from_this_foe=opponents.damage_by_target[foe.target],
        )

    return sorted(turn.hostiles, key=rank, reverse=True)


def choose_melee_attack(turn: Turn, targets: Iterable[Creature], *, make_space: bool) -> UseAbility | None:
    """Try each target in priority order, using a push only when it can create space."""
    from tor_client_bot import Injury

    for foe in targets:
        if make_space and foe.injury is not Injury.NEAR_DEATH:
            push = turn.attack(foe, technique="dislocating_strike")
            if push and has_push_space(turn, foe):
                return push
        attack = turn.attack(foe, technique="rattling_blow") or turn.attack(foe)
        if attack:
            return attack
    return None


def clear_shots(turn: Turn, max_distance: int) -> Iterator[Shot]:
    """Shots at hostiles, aimed so that nothing in view stops them on the way."""
    aims = {foe.target: aim for foe in turn.hostiles if (aim := turn.clear_aim(foe, max_distance))}
    if not aims:
        return
    for shot in turn.ranged_attacks(max_distance=max_distance, hostile_only=True):
        if turn.flight_reaches(shot.offset, shot.target):
            yield shot
        elif (aim := aims.get(shot.target.target)) and (shot.range is None or shot.range.reaches(aim)):
            yield replace(shot, offset=aim)


def choose_projectile(shots: Iterable[Shot]) -> Shot | None:
    """Prefer launches over throws. Within each, prefer short range, then unknown, then long."""
    best_shot = None
    best_rank = None
    for shot in shots:
        if not shot.target.hostile:
            continue
        distance = max(map(abs, shot.offset))
        launched = shot.launcher is not None
        if not launched and (shot.equipped_throw or distance > 4):
            continue
        known_short = shot.range is not None and distance <= shot.range.short_cells
        if launched and known_short:
            return shot
        rank = launched, known_short, shot.range is None
        if best_rank is None or rank > best_rank:
            best_shot, best_rank = shot, rank
    return best_shot
