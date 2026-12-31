from typing import Any, Literal, TypedDict

class ActionResult(TypedDict, total=False):
    status: Literal[
        "confirmed", "rejected", "stale_observation", "intention_unavailable", "unknown_outcome"
    ]
    receipt: dict[str, Any]
    request_id: str | None
    code: str
    message: str
    page: dict[str, Any] | None

class UserMessageSegment(TypedDict, total=False):
    # Exactly one key: literal text, or a closed control id the bot maps itself.
    text: str
    control: Literal["move", "wait", "search", "pick_up", "inventory", "equip", "drink",
                     "read", "zap", "throw", "travel", "look", "open_door", "rest",
                     "save", "help"]

class UserMessage(TypedDict):
    style: Literal["tutorial", "hint", "narration"]
    # Controls named neutrally, for example "[pick up]".
    text: str
    segments: list[UserMessageSegment]

class Observation:
    # Includes, from the latest outcome, "user_messages": list[UserMessage] and
    # "perceived": the typed built-in perceptions, each a dict with a "kind".
    def data(self) -> dict[str, Any]: ...

class Session:
    @staticmethod
    def connect(address: str, token: str, actor: int) -> Session: ...
    def observe(self, diagnostics: bool = True) -> Observation: ...
    def command_receipt(self, request_id: str) -> ActionResult | None: ...
    def act(self, action: dict[str, Any], observation: Observation) -> ActionResult: ...
    def use_ability(self, observation: Observation, ability: str, target: str) -> ActionResult: ...
    def resume(self, observation: Observation) -> ActionResult: ...
    def cancel(self, observation: Observation) -> ActionResult: ...
    def advancement(self, input: str) -> ActionResult: ...
    def projectile_choices(
        self, observation: Observation, ability: str, phase: dict[str, Any], offset: int
    ) -> dict[str, Any] | None: ...
    def chart(
        self, observation: Observation, kind: Literal["monsters", "food", "magic", "mapping"]
    ) -> dict[str, Any] | None: ...
    def close(self) -> None: ...
