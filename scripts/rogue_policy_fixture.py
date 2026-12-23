"""Build disclosed cells and observations for the production and reference policy tests."""

AMULET = "Amulet of Yendor"


def cell(key, x=0, y=0, *, wall=False, down=False, up=False):
    return {"key": key, "position": {"x": x, "y": y, "z": 0}, "wall": wall,
            "stairs_down": down, "stairs_up": up}


def state(cells, *, actors=(), hostiles=(), abilities=(), inventory=(), ground=()):
    return {"observation": {
        "ready": True, "self_target": "player", "visible_cells": cells,
        "visible_actors": actors, "inventory": inventory, "ground_items": ground,
        "combat": {"hp": "10", "max_hp": "10", "terminal": False, "dead": False,
                   "preparation_remaining": None,
                   "actors": [{"actor": actor, "hostile": True} for actor in hostiles],
                   "own_stats": {"abilities": abilities, "nutrition": {"hunger": "normal"}}},
    }}


def player_turn(cells, *, inventory=(), ground=(), actors=(), hostiles=(), abilities=(), tick=0,
                combat=None, stats=None, interactions=None, known_item_uses=()):
    picture = state(cells, inventory=inventory, ground=ground, actors=actors,
                    hostiles=hostiles, abilities=abilities)
    view = picture["observation"]
    view["interactions"] = interactions or {}
    view["known_item_uses"] = known_item_uses
    view["combat"].update(combat or {})
    view["combat"]["own_stats"].update(stats or {})
    view["tick"] = str(tick)
    view["visible_actors"] = [{"id": "player", "name": "you", "position": {"x": 0, "y": 0, "z": 0}},
                              *actors]
    from tor_client_bot import Turn

    return Turn({"state": picture, "readiness": {"admission": True}})


def tile(x, y, *, wall=False):
    return cell(f"{x},{y}", x, y, wall=wall)
