"""Restore the state and memory that lean headless frames leave out.

By default `tor-client-headless` prints `state` and `memory` on ready frames
and whenever they change. Other frames carry `state_unchanged` or
`memory_unchanged` instead (see docs/reference/headless.md). A consumer that
reads every frame in order passes each parsed frame through one
`HeadlessFrames` to read the values the client held at that frame. Printed
cells are also read back with the default fields the wire omits.
"""

import copy
import json

MARKERS = (("state", "state_unchanged"), ("memory", "memory_unchanged"))

# The wire omits cell fields that hold these defaults (protocol 81). Process
# tools read printed cells with them filled in, as earlier protocols sent them.
CELL_DEFAULTS = {"object_presentation": None, "lit": False, "door": None, "trap": None,
                 "material": "", "stairs_up": False, "stairs_down": False, "wall": False,
                 "place_hint": False}
MEMORY_DEFAULTS = {**{key: value for key, value in CELL_DEFAULTS.items() if key != "lit"},
                   "asset": None}


def complete_cells(cells, defaults):
    """Fill omitted default fields of printed cells in place."""
    if not isinstance(cells, list):
        return
    for cell in cells:
        if isinstance(cell, dict):
            for key, value in defaults.items():
                cell.setdefault(key, value)


class HeadlessFrames:
    """Carries each field forward from the last frame that printed it."""

    def __init__(self):
        self.held = {}

    def restore(self, frame):
        """Fill unchanged fields in place from earlier frames; return the frame."""
        if not isinstance(frame, dict):
            return frame
        for field, marker in MARKERS:
            if frame.get(marker) is True:
                if field in frame:
                    raise ValueError(f"headless frame marks {field} unchanged but prints it")
                if field not in self.held:
                    raise ValueError(f"headless frame marks {field} unchanged before printing it")
                frame[field] = self.held[field]
            elif field in frame:
                self.held[field] = frame[field]
                complete_printed(field, frame[field])
        return frame


def complete_printed(field, value):
    """Fill the cell defaults of a newly printed state or memory."""
    if field == "memory":
        complete_cells(value, MEMORY_DEFAULTS)
    elif isinstance(value, dict):
        complete_cells((value.get("observation") or {}).get("visible_cells"), CELL_DEFAULTS)


def completed_state(state):
    """A copy of a raw wire state with the cell defaults printed frames carry.

    Use it to compare a state taken from a raw protocol message with a printed
    frame's state; the raw message itself is left unchanged.
    """
    state = copy.deepcopy(state)
    complete_printed("state", state)
    return state


def transcript_frames(lines, start=0):
    """Yield parsed headless frames from line offset `start`, restored.

    A lean frame names fields printed earlier, so lines before `start` are
    still read to hold them; only frames from `start` on are yielded. Restored
    fields are shared with the frame that printed them: read, don't mutate.
    """
    frames = HeadlessFrames()
    for index, line in enumerate(lines):
        if not line.startswith("{"):
            continue
        frame = frames.restore(json.loads(line))
        if index >= start:
            yield frame
