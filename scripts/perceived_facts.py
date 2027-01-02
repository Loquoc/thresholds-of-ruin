"""Typed facts about what a character perceived, as the server sends them.

A live outcome and a history entry carry the same dictionaries, so one value
checks both. Client wording is checked where a client words it.
"""

LIVE_KINDS = ("perceived", "action_interrupted", "user_message")


def perceived(kind, **fields):
    return {"kind": "perceived", "perceived": {"kind": kind, **fields}}


def interrupted(reason, **fields):
    return {"kind": "action_interrupted", "reason": {"type": reason, **fields}}


def refused(reason):
    return {"kind": "refused", "reason": reason}


def item_name(text, **private):
    return {**private, "text": text, "fallback": "item"}


def told(facts):
    """The perceptions, interruptions and authored messages among outcome facts."""
    return [fact for fact in facts if fact["kind"] in LIVE_KINDS]


def recorded(rows):
    """Every fact a history page recorded, in page order."""
    return [fact for row in rows for fact in row.get("facts", [])]


def perceptions(facts, kind):
    return [fact["perceived"] for fact in facts
            if fact["kind"] == "perceived" and fact["perceived"]["kind"] == kind]
