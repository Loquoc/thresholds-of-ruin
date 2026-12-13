"""Independent oracle for keyed rules draws in saved games.

Each owner (an actor, a region or the world) draws from its own SplitMix64
stream. A saved game stores the draw root and only the streams that have
advanced; any other owner's stream is at its start, derived from the root and
the owner alone. See ``crates/simulation/src/draws.rs``.
"""

MASK = (1 << 64) - 1
GAMMA = 0x9E3779B97F4A7C15
_TAGS = {"actor": 1, "region": 2, "world": 3}


def random_word(state):
    """Advance ``state`` by one SplitMix64 word; return ``(state, word)``."""
    state = (state + GAMMA) & MASK
    value = state
    value = ((value ^ (value >> 30)) * 0xBF58476D1CE4E5B9) & MASK
    value = ((value ^ (value >> 27)) * 0x94D049BB133111EB) & MASK
    return state, value ^ (value >> 31)


def uniform_below(state, bound):
    """Rejection-sampled ``[0, bound)``; return ``(state, value)``."""
    limit = MASK - (MASK % bound)
    while True:
        state, value = random_word(state)
        if value < limit:
            return state, value % bound


def die(state, sides):
    state, value = uniform_below(state, sides)
    return state, value + 1


def start(root, kind, owner_id=0):
    """An owner's first stream state."""
    data = b"tor-rules-draws-v1"
    parts = [data, root.to_bytes(8, "little"), bytes([_TAGS[kind]]), owner_id.to_bytes(8, "little")]
    value = 0xCBF29CE484222325
    for part in parts:
        for byte in part:
            value = ((value ^ byte) * 0x100000001B3) & MASK
    _, word = random_word(value)
    return word


def stream(game, kind, owner_id=0):
    """The owner's current stream state in a saved ``game`` checkpoint value."""
    draws = game["draws"]
    for owner, state in draws["streams"]:
        if owner["kind"] == kind and owner.get("id", 0) == owner_id:
            return state
    return start(draws["root"], kind, owner_id)


def actor_stream(game, actor):
    return stream(game, "actor", actor)


def advanced(root, kind, owner_id, words):
    """An owner's stream state after ``words`` unrejected draws from its start."""
    return (start(root, kind, owner_id) + words * GAMMA) & MASK


# Actor 1's first word under this root is a multiple of FIRST_WORD_MODULUS, so
# actor 1's first die of any side count that divides it (1d3, 1d8, 1d400, ...)
# rolls exactly 1, and its second word rolls 8 on 1d8. Tests use it as a
# source-algebra anchor: the expected result follows from the authored dice,
# not from running the kernel.
FIRST_WORD_MODULUS = 2**5 * 3**2 * 5**3 * 7
ZERO_ROLL_SEED = 615682
