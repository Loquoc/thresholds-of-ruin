"""Restore the state and memory that lean headless frames leave out.

By default `tor-client-headless` prints `state` and `memory` on ready frames
and whenever they change. Other frames carry `state_unchanged` or
`memory_unchanged` instead (see docs/reference/headless.md). A consumer that
reads every frame in order passes each parsed frame through one
`HeadlessFrames` to read the values the client held at that frame.
"""

import json

MARKERS = (("state", "state_unchanged"), ("memory", "memory_unchanged"))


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
        return frame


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
