"""Derive the Sunken Wilds, an underground wilderness of rival factions.

Every current mob lives here: the 26 Rogue species, the ruin scout, stone
guardian and ember wisp of `scenarios/first-dungeon`, and the ghost of
`scenarios/haunted-chapel`. Catalog and rules files are copies of
`scenarios/rogue-exploration` with exact, checked edits: each Rogue archetype
joins one of the wilds' factions and some species' behavior is retuned for
their niche. The borrowed species, the manifest, the regions and the scripts'
bindings are authored here; `scripts/wilds.luau` is authored by hand.

Seven of the ten regions are generated `rooms` regions whose creature groups
spawn together, form packs and patrol. No region has stairs: neighbouring
regions join side by side through portals. Rerun after Rogue, first-dungeon or
haunted-chapel catalog changes, then validate:

    python scripts/generate_sunken_wilds.py [output-directory]
    target/debug/tor-scenario validate scenarios/sunken-wilds
"""
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ROGUE = ROOT / "scenarios/rogue-exploration"
RUINS = ROOT / "scenarios/first-dungeon"
CHAPEL = ROOT / "scenarios/haunted-chapel"
OUT = ROOT / "scenarios/sunken-wilds"
COPIED = ("bodies", "items")

# Which faction each borrowed archetype belongs to.
FACTIONS = {
    "herd": ["rogue.emu", "rogue.quagga"],
    "grove": ["rogue.centaur", "rogue.black_unicorn"],
    "fey": ["rogue.nymph", "rogue.leprechaun"],
    "warband": ["rogue.orc", "rogue.hobgoblin", "rogue.troll"],
    "fen": ["rogue.snake", "rogue.rattlesnake", "rogue.aquator", "rogue.venus_flytrap"],
    "sky": ["rogue.bat", "rogue.kestrel", "rogue.griffin"],
    "frost": ["rogue.yeti", "rogue.ice_monster", "rogue.jabberwock"],
    "undead": ["rogue.zombie", "rogue.wraith", "rogue.vampire", "rogue.phantom", "ghost"],
    "wyrm": ["rogue.dragon", "rogue.medusa", "rogue.xeroc"],
    "wardens": ["dungeon.guardian", "dungeon.wisp"],
    "scavengers": ["dungeon.scout"],
}
# Directed hostility: whom each faction's creatures fight on sight. The herd
# fights no one; the scavengers leave delvers alone.
HOSTILE = {
    "delvers": ["warband", "fey", "fen", "sky", "frost", "undead", "wyrm", "wardens"],
    "herd": [],
    "grove": ["warband", "undead"],
    "fey": ["delvers"],
    "warband": ["delvers", "herd", "grove", "fey", "frost", "scavengers"],
    "fen": ["delvers", "herd", "fey", "warband", "scavengers"],
    "sky": ["delvers", "herd"],
    "frost": ["delvers", "warband"],
    "undead": ["delvers", "herd", "grove", "fey", "warband", "sky", "frost", "scavengers"],
    # The roost's deep monsters leave delvers alone until provoked; taking the
    # heartstone provokes the dragon.
    "wyrm": ["warband", "scavengers"],
    "wardens": ["delvers", "scavengers"],
    "scavengers": ["wardens", "warband"],
}
ALLIES = {"grove": ["herd", "fey"], "herd": ["grove"], "fey": ["grove"]}
WARY = {
    "herd": ["warband", "sky", "frost", "fen", "undead", "wyrm"],
    "fey": ["warband"],
    "scavengers": ["undead", "wyrm"],
}
# Behavior retuned for each species' niche, over Rogue's own settings.
BEHAVIOR = {
    "rogue.emu": {"disposition": "passive", "bravery": 20, "home_range": 16},
    "rogue.quagga": {"disposition": "passive", "bravery": 30, "home_range": 16},
    "rogue.centaur": {"disposition": "mean", "bravery": 70},
    "rogue.black_unicorn": {"bravery": 80},
    "rogue.leprechaun": {"disposition": "greedy", "home_range": 8},
    "rogue.orc": {"disposition": "greedy"},
    "rogue.troll": {"bravery": 90, "home_range": 6},
    "rogue.yeti": {"disposition": "mean"},
    "rogue.jabberwock": {"disposition": "mean", "home_range": 20},
    "rogue.kestrel": {"home_range": 20},
    "rogue.griffin": {"disposition": "passive", "home_range": 8},
    "rogue.dragon": {"idle": "wait", "bravery": 100, "home_range": 6},
    "rogue.medusa": {"home_range": 8},
    "rogue.zombie": {"bravery": 100},
    "rogue.wraith": {"disposition": "mean", "bravery": 100},
    "rogue.vampire": {"bravery": 90},
    "rogue.phantom": {"disposition": "mean"},
}
PROFILES = (
    "ai_profiles = { wild = { flee_percent = 25 }, skittish = { flee_percent = 60 }, "
    "fearless = { flee_percent = 0 } }"
)
WALL_HEIGHT = 2


def read(path):
    return path.read_text(encoding="utf-8").replace("\r\n", "\n")


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(text.encode("utf-8"))


def value(item):
    if isinstance(item, bool):
        return "true" if item else "false"
    if isinstance(item, (int, float)):
        return repr(item)
    if isinstance(item, str):
        return '"' + item.replace("\\", "\\\\").replace('"', '\\"') + '"'
    if isinstance(item, list):
        return "[" + ", ".join(value(entry) for entry in item) + "]"
    if isinstance(item, dict):
        return "{ " + ", ".join(f"{key(k)} = {value(v)}" for k, v in item.items()) + " }"
    raise SystemExit(f"cannot write {item!r}")


def key(name):
    return name if re.fullmatch(r"[A-Za-z0-9_-]+", name) else value(name)


def table(header, entries):
    return f"[{header}]\n" + "".join(f"{key(k)} = {value(v)}\n" for k, v in entries.items())


def faction_of(archetype):
    found = [name for name, members in FACTIONS.items() if archetype in members]
    if len(found) != 1:
        raise SystemExit(f"{archetype} needs exactly one faction, has {found}")
    return found[0]


def rogue_actors(text):
    """Each Rogue archetype's one faction line moves to its wilds faction."""
    lines = text.split("\n")
    current = None
    seen = []
    for index, line in enumerate(lines):
        header = re.fullmatch(r'\[actors\."(rogue\.[a-z_]+)"(\.creature)?\]', line)
        if header:
            current = header.group(1)
            continue
        if current is None or 'faction = "dungeon_foes"' not in line:
            continue
        if line.count('faction = "dungeon_foes"') != 1 or current in seen:
            raise SystemExit(f"unexpected faction shape for {current}")
        lines[index] = line.replace('faction = "dungeon_foes"', f'faction = "{faction_of(current)}"')
        seen.append(current)
    expected = [name for members in FACTIONS.values() for name in members if name.startswith("rogue.")]
    if sorted(seen) != sorted(expected):
        raise SystemExit(f"faction edits {sorted(seen)} do not match {sorted(expected)}")
    return "\n".join(lines)


def rogue_creatures(text):
    """Each retuned species' one inline behavior table takes its overrides."""
    lines = text.split("\n")
    current = None
    done = []
    for index, line in enumerate(lines):
        header = re.fullmatch(r'\[creatures\.species\."(rogue\.[a-z_]+)"\]', line)
        if header:
            current = header.group(1)
            continue
        if current not in BEHAVIOR or not line.startswith("behavior = {"):
            continue
        if current in done:
            raise SystemExit(f"{current} has two behavior tables")
        behavior = tomllib.loads(line)["behavior"]
        behavior.update(BEHAVIOR[current])
        lines[index] = "behavior = " + value(behavior)
        done.append(current)
    if sorted(done) != sorted(BEHAVIOR):
        raise SystemExit(f"behavior edits {sorted(done)} do not match {sorted(BEHAVIOR)}")
    return "\n".join(lines)


def ruins_module(first_dungeon):
    """The ruin scout, stone guardian and ember wisp, with their species."""
    actors = tomllib.loads(read(RUINS / "catalog/actors.toml"))["actors"]
    species = first_dungeon["creatures"]["species"]
    if sorted(actors) != ["dungeon.guardian", "dungeon.scout", "dungeon.wisp"]:
        raise SystemExit(f"first-dungeon actors changed: {sorted(actors)}")
    parts = ['# The first dungeon\'s ruin dwellers, copied with wilds factions.\nnamespace = "dungeon"\n']
    for name, actor in actors.items():
        actor = dict(actor)
        creature = dict(actor["creature"])
        if creature["faction"] != "ruin":
            raise SystemExit(f"{name} left the ruin faction")
        creature["faction"] = faction_of(name)
        actor["creature"] = creature
        parts.append(table(f'actors."{name}"', actor))
    borrowed = {actor["creature"]["species"] for actor in actors.values()}
    return "\n".join(parts), {name: species[name] for name in sorted(borrowed)}


def manifest(rogue, chapel, ruin_species):
    character = rogue["characters"]
    species = dict(ruin_species)
    species["ghost"] = chapel["creatures"]["species"]["ghost"]
    ghost = chapel["archetypes"]["ghost"]
    ghost = {**ghost, "creature": {**ghost["creature"], "faction": "undead"}}
    archetypes = {
        "ghost": ghost,
        "cold_iron_dagger": chapel["archetypes"]["cold_iron_dagger"],
        "veil_incense": chapel["archetypes"]["veil_incense"],
        "wilds.heartstone": {
            "identity": "item.amulet.heartstone",
            "name": "heartstone",
            "asset": "item.jewelry.amulet",
            "class": "amulet",
            "magical": True,
            "stackable": False,
        },
    }
    assets = sorted({*rogue["assets"]["dungeon"], *chapel["assets"]["stone"]})
    plane = dict(chapel["planes"]["ethereal"])
    plane["regions"] = [1009]
    plane["overlaps"] = [{"from": 9, "min": [0, 0, 0], "max": [13, 8, 1], "to": 1009, "origin": [0, 0, 0]}]
    zones = {
        "camp": {"biome": "dungeon.ancient_blocks"},
        "meadow": {"biome": "civic.root_choked"},
        "warcamp": {"biome": "workings.collapse"},
        "glade": {"biome": "cavern.geode"},
        "fen": {"biome": "cavern.watercourse"},
        "frost": {"biome": "cave.glacier"},
        "ruins": {"biome": "dungeon.threshold_ruin"},
        "barrow": {"biome": "crypt.granite"},
        "chapel": {"biome": "hall.stone"},
        "grey_chapel": {"biome": "hall.misty"},
        "roost": {"biome": "tube.volcanic"},
    }
    head = f'''# The Sunken Wilds: an underground wilderness where rival factions graze,
# hunt, raid and haunt. Generated by scripts/generate_sunken_wilds.py; edit
# that script and rerun it, then validate.
format = {rogue["format"]}
id = "sunken-wilds"
version = "1.0"
ruleset = "rules.toml"
modules = ["catalog/creatures.toml", "catalog/bodies.toml", "catalog/actors.toml", "catalog/items.toml", "catalog/ruins.toml"]
default_character = 1
themes = ["wilds"]
zones = {value(zones)}
factions = {value(HOSTILE)}
relations = {{ allies = {value(ALLIES)}, wary = {value(WARY)} }}
{PROFILES}
'''
    characters = []
    for preset in character:
        preset = dict(preset)
        preset["anchor"] = "1/start"
        creature = dict(preset.pop("creature"))
        loadout = preset.pop("loadout")
        lines = [f"{key(k)} = {value(v)}" for k, v in preset.items()]
        lines.append("loadout = [\n" + "".join(f"  {value(entry)},\n" for entry in loadout) + "]")
        characters.append("[[characters]]\n" + "\n".join(lines) + "\n" + table("characters.creature", creature))
    species_tables = "\n".join(table(f"creatures.species.{key(name)}", entries) for name, entries in species.items())
    archetype_tables = "\n".join(table(f"archetypes.{key(name)}", entries) for name, entries in archetypes.items())
    return (
        head
        + "\n"
        + "\n".join(characters)
        + "\n# Borrowed species: the ruin dwellers and the chapel ghost.\n"
        + species_tables
        + "\n"
        + archetype_tables
        + "\n"
        + table("assets", {"wilds": assets})
        + "\n# The Ethereal Plane lies against the drowned chapel.\n"
        + table("planes.ethereal", plane)
        + "\n"
        + SCRIPTING
    )


SCRIPTING = '''[scripting]
scripts = ["scripts/wilds.luau"]

[scripting.variables]
rally_heard = { scope = "scenario", type = "int", default = -1500 }
hunt_heard = { scope = "scenario", type = "int", default = -1500 }
fey_1 = { scope = "scenario", type = "text", default = "" }
fey_2 = { scope = "scenario", type = "text", default = "" }
fey_3 = { scope = "scenario", type = "text", default = "" }

[[scripting.hooks]]
on = "run_started"
handler = "wilds.start"

[[scripting.hooks]]
on = "region_first_visit"
handler = "wilds.arrived"

[[scripting.hooks]]
on = "moved"
anchor = "1/start"
handler = "wilds.check"

[[scripting.hooks]]
on = "item_taken"
item = 100
handler = "wilds.heartstone_taken"

[[scripting.hooks]]
on = "died"
actor = "selected"
handler = "wilds.died"

# Raiders that join a fight, or hear one in their camp, rally into one warband.
[[scripting.hooks]]
on = "engaged"
region = 2
actors = "creature"
handler = "wilds.rally"

[[scripting.hooks]]
on = "engaged"
region = 3
actors = "creature"
handler = "wilds.rally"

[[scripting.hooks]]
on = "alerted"
region = 3
actors = "creature"
handler = "wilds.rally"

# A hunted herd animal bolts from its hunter.
[[scripting.hooks]]
on = "engaged"
region = 2
actors = "creature"
handler = "wilds.hunted"

# The glade's fey remember the delvers' footsteps and cry thief.
[[scripting.hooks]]
on = "alerted"
region = 4
actors = "creature"
handler = "wilds.fey_listen"

[[scripting.hooks]]
on = "item_taken"
region = 4
handler = "wilds.fey_gold"

# Deaths in the barrow and chapel feed the vampire's hunger.
[[scripting.hooks]]
on = "died"
region = 9
actors = "any"
handler = "wilds.chapel_death"

[[scripting.hooks]]
on = "cross_plane_struck"
actors = "creature"
handler = "wilds.ghost_touch"

[[scripting.hooks]]
on = "plane_shifted"
handler = "wilds.plane_arrival"
'''


def portal(at, direction, to):
    return {"at": at, "direction": direction, "to": to, "height": WALL_HEIGHT}


def group(archetypes, count, ai="wild", pack=False, patrol=0):
    entry = {"archetypes": archetypes, "ai": ai, "count": count}
    if pack:
        entry["pack"] = True
    if patrol:
        entry["patrol"] = patrol
    return entry


# Generated regions: (id, name, zone, size, anchors, portals, rooms, pool,
# groups, items). Anchors sit on the edge their portal crosses.
GENERATED = [
    (2, "Rootwild Meadow", "meadow", [32, 24, 2],
     {"west": [0, 12, 0], "east": [31, 12, 0], "north": [16, 0, 0], "south": [16, 23, 0]},
     [portal([0, 12, 0], "west", "1/east"), portal([31, 12, 0], "east", "3/west"),
      portal([16, 0, 0], "north", "4/south"), portal([16, 23, 0], "south", "5/north")],
     [9, 13],
     {"archetypes": ["rogue.kestrel"], "ai": "wild", "count": [1, 2]},
     [group(["rogue.emu", "rogue.emu", "rogue.quagga"], [4, 6], "skittish", pack=True),
      group(["rogue.quagga"], [2, 3], "skittish", pack=True),
      group(["rogue.centaur", "rogue.centaur", "rogue.black_unicorn"], [2, 3], pack=True, patrol=5),
      group(["rogue.orc", "rogue.hobgoblin"], [2, 3], pack=True, patrol=4)],
     {"archetypes": ["rogue.fruit", "rogue.fruit", "rogue.ration", "rogue.clean_bandage"], "count": [3, 5]}),
    (3, "Scree Warcamp", "warcamp", [32, 20, 2],
     {"west": [0, 10, 0], "east": [31, 10, 0]},
     [portal([0, 10, 0], "west", "2/east"), portal([31, 10, 0], "east", "6/west")],
     [8, 12],
     None,
     [group(["rogue.orc", "rogue.orc", "rogue.hobgoblin"], [4, 6], pack=True, patrol=6),
      group(["rogue.hobgoblin"], [2, 3], pack=True),
      group(["rogue.troll"], [1, 1], "fearless")],
     {"archetypes": ["rogue.gold", "rogue.gold", "rogue.gold", "rogue.dagger", "rogue.spear",
                     "rogue.leather_armor", "rogue.ration"], "count": [5, 8]}),
    (4, "Geode Glade", "glade", [30, 18, 2],
     {"south": [15, 17, 0], "east": [29, 9, 0]},
     [portal([15, 17, 0], "south", "2/north"), portal([29, 9, 0], "east", "7/west")],
     [7, 10],
     {"archetypes": ["rogue.venus_flytrap"], "ai": "wild", "count": [1, 2]},
     # The nymphs drift between pools together; each leprechaun keeps its own hoard.
     [group(["rogue.nymph"], [2, 3], pack=True, patrol=3),
      group(["rogue.leprechaun"], [2, 3])],
     {"archetypes": ["rogue.gold", "rogue.gold", "rogue.healing", "rogue.see_invisible"], "count": [4, 7]}),
    (5, "Drowned Fen", "fen", [32, 20, 2],
     {"north": [16, 0, 0], "east": [31, 10, 0]},
     [portal([16, 0, 0], "north", "2/south"), portal([31, 10, 0], "east", "8/west")],
     [8, 12],
     {"archetypes": ["rogue.venus_flytrap"], "ai": "wild", "count": [2, 3]},
     [group(["rogue.snake", "rogue.snake", "rogue.rattlesnake"], [3, 5]),
      group(["rogue.aquator"], [2, 3]),
      group(["rogue.bat"], [2, 4], pack=True, patrol=4)],
     {"archetypes": ["rogue.ration", "rogue.healing", "rogue.dagger", "rogue.arrow", "rogue.shortbow"], "count": [2, 4]}),
    (6, "Rime Hollow", "frost", [32, 18, 2],
     {"west": [0, 9, 0], "north": [16, 0, 0]},
     [portal([0, 9, 0], "west", "3/east"), portal([16, 0, 0], "north", "7/south")],
     [7, 10],
     None,
     [group(["rogue.yeti"], [2, 3], pack=True, patrol=4),
      group(["rogue.ice_monster"], [2, 3]),
      group(["rogue.jabberwock"], [1, 1], "fearless", patrol=3)],
     {"archetypes": ["rogue.gold", "rogue.ring_mail", "rogue.wand_fire", "rogue.extra_healing"], "count": [2, 3]}),
    (7, "Threshold Ruins", "ruins", [32, 20, 2],
     {"west": [0, 10, 0], "south": [16, 19, 0], "east": [31, 10, 0]},
     [portal([0, 10, 0], "west", "4/east"), portal([16, 19, 0], "south", "6/north"),
      portal([31, 10, 0], "east", "10/west")],
     [8, 12],
     None,
     [group(["dungeon.scout"], [3, 4], pack=True, patrol=6),
      group(["dungeon.guardian"], [2, 3], "fearless"),
      group(["dungeon.wisp"], [2, 4], pack=True),
      group(["rogue.medusa"], [1, 1])],
     {"archetypes": ["rogue.gold", "rogue.identify_scroll", "rogue.enchant_weapon", "rogue.extra_healing"], "count": [3, 5]}),
    (8, "Root Barrow", "barrow", [32, 18, 2],
     {"west": [0, 9, 0], "east": [31, 9, 0]},
     [portal([0, 9, 0], "west", "5/east"), portal([31, 9, 0], "east", "9/west")],
     [7, 10],
     None,
     [group(["rogue.zombie"], [4, 6], "fearless", pack=True, patrol=5),
      group(["rogue.wraith"], [2, 3], "fearless"),
      group(["rogue.phantom"], [1, 2], "fearless")],
     {"archetypes": ["rogue.gold", "rogue.chain_mail", "rogue.remove_curse"], "count": [2, 4]}),
]


def generated_region(spec):
    number, name, zone, size, anchors, portals, rooms, pool, groups, items = spec
    generate = {"generator": "rooms", "version": 2, "rooms": rooms}
    if pool:
        generate["actors"] = pool
    generate["items"] = items
    generate["groups"] = groups
    lines = [
        "# Generated: only bounds, entries and links are authored here.",
        f"id = {number}",
        f"name = {value(name)}",
        f"zone = {value(zone)}",
        f"size = {value(size)}",
        f"anchors = {value(anchors)}",
        f"portals = {value(portals)}",
        "",
        "[generate]",
    ]
    lines += [f"{key(k)} = {value(v)}" for k, v in generate.items() if k != "groups"]
    lines.append("groups = [\n" + "".join(f"  {value(entry)},\n" for entry in groups) + "]")
    return "\n".join(lines) + "\n"


def pillars(cells):
    return [[x, y, z] for x, y in cells for z in range(WALL_HEIGHT)]


AUTHORED = {
    1: f'''# The delvers' camp, where every run starts and ends.
id = 1
name = "Delvers' Camp"
zone = "camp"
size = [12, 9, 2]
gravity = [0, 0, -1]
anchors = {{ start = [3, 4, 0], east = [11, 4, 0] }}
portals = {value([portal([11, 4, 0], "east", "2/west")])}
places = [{{ at = [3, 4, 0], name = "Delvers' camp" }}]
walls = {value(pillars([(6, 2), (6, 6)]))}
items = [{{ id = 10, at = [2, 2, 0], archetype = "rogue.ration", quantity = 2 }}, {{ id = 11, at = [2, 6, 0], archetype = "rogue.clean_bandage", quantity = 2 }}, {{ id = 12, at = [4, 6, 0], archetype = "rogue.healing" }}]
''',
    9: f'''# The drowned chapel. Its whole floor lies against the Ethereal Plane, where
# ghosts drift; the vampire keeps to the altar.
id = 9
name = "Drowned Chapel"
zone = "chapel"
size = [14, 9, 2]
chamber = true
gravity = [0, 0, -1]
anchors = {{ west = [0, 4, 0], north = [7, 0, 0], altar = [11, 4, 0] }}
portals = {value([portal([0, 4, 0], "west", "8/east"), portal([7, 0, 0], "north", "10/south")])}
places = [{{ at = [11, 4, 0], name = "Drowned altar" }}]
walls = {value(pillars([(4, 2), (4, 6), (8, 2), (8, 6)]))}
actors = [{{ id = 60, at = [11, 4, 0], archetype = "rogue.vampire", controller = "ai", ai = "fearless", home = [11, 4, 0], patrol = [[11, 4, 0], [6, 4, 0]] }}]
items = [{{ id = 61, at = [2, 7, 0], archetype = "cold_iron_dagger" }}, {{ id = 62, at = [12, 7, 0], archetype = "veil_incense" }}, {{ id = 63, at = [12, 1, 0], archetype = "rogue.gold", quantity = 30 }}]
''',
    1009: '''# The chapel's Ethereal counterpart, where its ghosts drift.
id = 1009
name = "Grey Chapel"
zone = "grey_chapel"
size = [14, 9, 2]
gravity = [0, 0, 0]
anchors = { haunt = [6, 4, 0] }
actors = [{ id = 64, at = [6, 4, 0], archetype = "ghost", controller = "ai", ai = "fearless", pack = 9, patrol = [[6, 4, 0], [2, 2, 0], [2, 6, 0]] }, { id = 65, at = [10, 6, 0], archetype = "ghost", controller = "ai", ai = "fearless", pack = 9 }]
''',
    10: f'''# The ember roost: the dragon's hoard, its griffin wardens and a xeroc
# waiting by the entry in the guise of an ordinary thing. The old dragon is
# slow, and the heartstone lies in its sight, four steps from its hoard.
id = 10
name = "Ember Roost"
zone = "roost"
size = [18, 12, 2]
chamber = true
gravity = [0, 0, -1]
anchors = {{ west = [0, 5, 0], south = [7, 11, 0], hoard = [14, 5, 0] }}
portals = {value([portal([0, 5, 0], "west", "7/east"), portal([7, 11, 0], "south", "9/north")])}
places = [{{ at = [14, 5, 0], name = "Dragon's hoard" }}]
walls = {value(pillars([(5, 2), (5, 8), (10, 2), (10, 8), (12, 3), (12, 7)]))}
actors = [{{ id = 70, at = [14, 5, 0], archetype = "rogue.dragon", controller = "ai", ai = "fearless", turn_ticks = 160, home = [14, 5, 0] }}, {{ id = 71, at = [9, 4, 0], archetype = "rogue.griffin", controller = "ai", ai = "wild", pack = 10, patrol = [[9, 4, 0], [3, 2, 0], [3, 9, 0], [9, 7, 0]] }}, {{ id = 72, at = [9, 6, 0], archetype = "rogue.griffin", controller = "ai", ai = "wild", pack = 10 }}, {{ id = 73, at = [2, 5, 0], archetype = "rogue.xeroc", controller = "ai", ai = "wild" }}, {{ id = 74, at = [3, 3, 0], archetype = "rogue.bat", controller = "ai", ai = "wild" }}]
items = [{{ id = 100, at = [14, 9, 0], archetype = "wilds.heartstone" }}, {{ id = 101, at = [14, 4, 0], archetype = "rogue.gold", quantity = 60 }}, {{ id = 102, at = [15, 6, 0], archetype = "rogue.gold", quantity = 45 }}, {{ id = 103, at = [13, 6, 0], archetype = "rogue.gold", quantity = 25 }}]
''',
}


def main(out=OUT):
    """Write every generated file under `out`; the scripts stay hand-authored."""
    rogue = tomllib.loads(read(ROGUE / "scenario.toml"))
    chapel = tomllib.loads(read(CHAPEL / "scenario.toml"))
    first_dungeon = tomllib.loads(read(RUINS / "scenario.toml"))
    write(out / "catalog/actors.toml", rogue_actors(read(ROGUE / "catalog/actors.toml")))
    write(out / "catalog/creatures.toml", rogue_creatures(read(ROGUE / "catalog/creatures.toml")))
    for name in COPIED:
        write(out / f"catalog/{name}.toml", read(ROGUE / f"catalog/{name}.toml"))
    module, ruin_species = ruins_module(first_dungeon)
    write(out / "catalog/ruins.toml", module)
    write(out / "rules.toml", read(ROGUE / "rules.toml"))
    write(out / "scenario.toml", manifest(rogue, chapel, ruin_species))
    for spec in GENERATED:
        write(out / f"regions/{spec[0]}.toml", generated_region(spec))
    for number, text in AUTHORED.items():
        write(out / f"regions/{number}.toml", text)
    return out


if __name__ == "__main__":
    written = main(Path(sys.argv[1]) if len(sys.argv) > 1 else OUT)
    print(f"wrote {written}: {len(GENERATED)} generated and {len(AUTHORED)} authored regions")
