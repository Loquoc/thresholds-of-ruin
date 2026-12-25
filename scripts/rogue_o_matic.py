"""Play the Rogue scenario through the Python player API."""

import argparse
import json
import os

DEFAULT_OBJECTIVE_IDENTITY = "item.amulet.amulet-of-yendor"
DEFAULT_RETRIEVAL_DEPTH = 26


def player_exit_code(terminal: str) -> int:
    return 0 if terminal == "victory" else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--connect", default="127.0.0.1:4000")
    parser.add_argument("--actor", type=int, default=1)
    parser.add_argument("--budget", type=int, default=20_000)
    parser.add_argument("--retrieval-depth", type=int, default=DEFAULT_RETRIEVAL_DEPTH)
    parser.add_argument("--objective-identity", default=DEFAULT_OBJECTIVE_IDENTITY)
    parser.add_argument("--record-decisions", action="store_true",
                        help="include player observations and consulted choices in the JSON trace")
    args = parser.parse_args()
    if args.retrieval_depth < 1:
        parser.error("Retrieval depth must be positive")
    from rogue_player import Adventurer
    from rogue_runner import play
    from tor_client_bot import Session

    def emit(row):
        print(json.dumps(row), flush=True)

    with Session.connect(args.connect, os.environ["TOR_SERVER_TOKEN"], args.actor, repeatable_cells=True) as game:
        player = Adventurer(args.retrieval_depth, args.objective_identity)
        report = play(game, player, args.budget, emit, record_decisions=args.record_decisions)
        emit(report)
        return player_exit_code(report["terminal"])


if __name__ == "__main__":
    raise SystemExit(main())
