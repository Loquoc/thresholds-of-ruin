"""Track experiments with items whose effects the player has yet to identify."""

from collections.abc import Iterable
from dataclasses import dataclass, field

from rogue_activity import receipt_history_expired
from tor_client_bot import AbilityOutcome, ActivityPhase, Device, DeviceActivation, Item, ItemUse, OutgoingAbility, Result, Turn


def trial_appearance(item: Item) -> str:
    """Recognize a sampled item type even when a different instance is offered."""
    return item.appearance or item.name


def stack_was_reduced(turn: Turn, original: Item) -> bool:
    """A missing or smaller stack is evidence of consumption after an interrupted trial."""
    remaining = next((item.quantity for item in turn.inventory if item.target == original.target), 0)
    return remaining < original.quantity


@dataclass(frozen=True)
class PendingScrollTrial:
    floor: int
    submitted_at: int
    receipt: Result
    scroll: Item


@dataclass
class PotionTrials:
    sampled: set[str] = field(default_factory=set)
    pending: tuple[Item, Result] | None = None
    submitted_at: int | None = None

    def choose(self, turn: Turn) -> Item | None:
        if self.pending is not None or (self.submitted_at is not None and turn.tick <= self.submitted_at):
            return None
        return next((item for item in turn.inventory
                     if item.identity is None and ItemUse.DRINK in item.uses
                     and trial_appearance(item) not in self.sampled), None)

    def admitted(self, turn: Turn, potion: Item, receipt: Result | None) -> None:
        self.submitted_at = turn.tick
        appearance = trial_appearance(potion)
        if receipt and receipt.activity and appearance not in self.sampled:
            self.pending = potion, receipt
        else:
            self.sampled.add(appearance)

    def observe(self, turn: Turn) -> None:
        if self.pending is None:
            return
        potion, receipt = self.pending
        phase = turn.outcome_of(receipt)
        if phase in (ActivityPhase.FAILED, ActivityPhase.CANCELLED):
            if stack_was_reduced(turn, potion):
                self.sampled.add(trial_appearance(potion))
        elif phase is ActivityPhase.RESOLVED or receipt_history_expired(turn, phase, self.submitted_at):
            self.sampled.add(trial_appearance(potion))
        else:
            return
        self.pending = None


@dataclass
class ScrollTrials:
    """Track sampled appearances across floors and interrupted reads on each floor."""

    sampled: set[str] = field(default_factory=set)
    stalled: set[tuple[int, str]] = field(default_factory=set)
    pending: PendingScrollTrial | None = None
    tried_in_encounter: bool = False

    def choose(self, turn: Turn, floor: int, *, at_exit: bool) -> Item | None:
        if self.pending is not None:
            return None
        for item in turn.inventory:
            if item.identity is not None or ItemUse.READ not in item.uses:
                continue
            if (floor, item.target) in self.stalled:
                continue
            if at_exit and trial_appearance(item) in self.sampled:
                continue
            return item
        return None

    def spare_copy(self, turn: Turn) -> Item | None:
        """Another copy of a scroll that did not name itself when read.

        Every harmful scroll names itself. Those that never do enchant or protect armor, lift curses or scare.
        """
        if self.pending is not None:
            return None
        return next((item for item in turn.inventory
                     if item.identity is None and ItemUse.READ in item.uses
                     and trial_appearance(item) in self.sampled), None)

    def record_sample(self, scroll: Item) -> None:
        self.sampled.add(trial_appearance(scroll))
        self.tried_in_encounter = True

    def admitted(self, turn: Turn, floor: int, scroll: Item, receipt: Result | None) -> None:
        if receipt and receipt.activity:
            self.pending = PendingScrollTrial(floor, turn.tick, receipt, scroll)
        else:
            self.record_sample(scroll)

    def observe(self, turn: Turn) -> None:
        trial = self.pending
        if trial is None:
            return
        phase = turn.outcome_of(trial.receipt)
        if phase in (ActivityPhase.FAILED, ActivityPhase.CANCELLED):
            self.interrupted(turn)
            return
        if phase is ActivityPhase.RESOLVED or receipt_history_expired(turn, phase, trial.submitted_at):
            self.record_sample(trial.scroll)
            self.pending = None

    def interrupted(self, turn: Turn) -> None:
        trial = self.pending
        if trial is None:
            return
        self.stalled.add((trial.floor, trial.scroll.target))
        if stack_was_reduced(turn, trial.scroll):
            self.record_sample(trial.scroll)
        self.pending = None


@dataclass
class PendingZap:
    target: str
    submitted_at: int
    receipt: Result | None
    appearance: str = ""
    was_light: bool = False
    was_unknown: bool = False
    saw_effect: bool = False


@dataclass
class WandTrials:
    """Track proven-empty unknown-charge devices and experiments per appearance."""

    tried_without_charge_count: set[str] = field(default_factory=set)
    sampled: set[str] = field(default_factory=set)
    # Sampled appearances whose target resisted the last zap, so that it told nothing about the wand.
    resisted: set[str] = field(default_factory=set)
    pending: PendingZap | None = None

    def can_spend_charge(self, device: Device) -> bool:
        if device.charges is None:
            return device.item.target not in self.tried_without_charge_count
        return device.charges > 0

    def can_experiment(self, device: Device) -> bool:
        item = device.item
        return (item.category == "wand" and item.identity is None
                and device.activation is DeviceActivation.DIRECTION
                and self.can_spend_charge(device) and trial_appearance(item) not in self.sampled)

    def can_repeat(self, device: Device) -> bool:
        """Whether an unknown wand has shown nothing yet, only because its target resisted."""
        item = device.item
        return (item.category == "wand" and item.identity is None
                and device.activation is DeviceActivation.DIRECTION
                and self.can_spend_charge(device) and trial_appearance(item) in self.resisted)

    def admitted(self, device: Device, *, experiment: bool, receipt: Result | None = None,
                 tick: int = 0) -> None:
        if experiment:
            self.sampled.add(trial_appearance(device.item))
        if device.charges is None:
            if receipt is None or receipt.activity is None:
                self.tried_without_charge_count.add(device.item.target)
            else:
                self.pending = PendingZap(
                    target=device.item.target,
                    submitted_at=tick,
                    receipt=receipt,
                    appearance=trial_appearance(device.item),
                    was_light=device.item.identity == "item.wand.wand-light",
                    was_unknown=device.item.identity is None,
                )

    def observe(self, turn: Turn, outgoing: Iterable[OutgoingAbility] = ()) -> None:
        pending = self.pending
        if pending is None:
            return
        if any(
            event.ability is not None and str(event.ability).startswith("rogue.wand_")
            for event in outgoing
        ):
            pending.saw_effect = True
        # A wand that has not identified itself still shows that it struck something, though not with what.
        unnamed = [event.outcome for event in outgoing if event.ability is None]
        if pending.was_unknown and unnamed:
            pending.saw_effect = True
            if AbilityOutcome.APPLIED not in unnamed:
                self.resisted.add(pending.appearance)
            else:
                self.resisted.discard(pending.appearance)
        if pending.was_light and turn.cell is not None and turn.cell.lit:
            pending.saw_effect = True
        if pending.was_unknown and any(
            item.target == pending.target and item.identity is not None
            for item in turn.inventory
        ):
            pending.saw_effect = True
        phase = turn.outcome_of(pending.receipt) if pending.receipt is not None else None
        if phase in (ActivityPhase.FAILED, ActivityPhase.CANCELLED):
            self.pending = None
            return
        if phase is ActivityPhase.RESOLVED or (
            pending.receipt is not None and receipt_history_expired(turn, phase, pending.submitted_at)
        ):
            if not pending.saw_effect:
                # A resolved zap that emitted no wand effect proves zero remaining charges.
                self.tried_without_charge_count.add(pending.target)
            self.pending = None
