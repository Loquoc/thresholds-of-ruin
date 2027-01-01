"""Offline validation and ordinary package startup through actual executables."""
from scalar_wire import u64
import json
import os
import re
import shutil
import subprocess
import tomllib
import unittest

from arena_matrix import toml_source
from perceived_facts import told
from process_harness import ProcessTestCase, ROOT, TOKEN, WIZARD_TOKEN, content_ids
from ruleset_sources import load_rules


def subject_build(name, corpse_identity):
    """An explicit one-HD subject for construction and persistence fixtures."""
    return ('{ species = "figure", name = ' + json.dumps(name, ensure_ascii=False)
            + ', corpse_identity = ' + json.dumps(corpse_identity) + ', faction = "neutral", binding = "intellect", starting_skills = ["heavy_weaponry", "athletics"], restoration = "choose_again", nutrition = { kind = "exempt" }, '
            'hit_dice = [{ source = "racial" }] }')


def add_subject_catalog(package):
    manifest = package / "scenario.toml"
    source = manifest.read_text(encoding="utf-8")
    source += ('\n[creatures.species.figure]\nbehavior = { disposition = "mean", idle = "explore", memory_ticks = 1000 }\nkind = "humanoid"\nattributes = { strength = 0, speed = 0, intellect = 0, willpower = 0, awareness = 0, presence = 0 }\nmelee = { skill = "heavy_weaponry", bonus = 2, wind_up = 60, recovery = 40, strikes = [{ offset = 0, check = { actor = "user", skill = { kind = "selected_weapon" }, against = { kind = "defense", defense = "physical" } }, on_success = [{ kind = "damage", damage = { kind = "components", components = [{ category = "impact", amount = { kind = "fixed", amount = 4 } }] } }], on_failure = [], descriptors = [], riders = [] }] }\nmodifiers = [{ scope = "always", op = { kind = "add", stat = { kind = "health" }, value = 33 } }]\n')
    manifest.write_text(source, encoding="utf-8", newline="\n")


class ScenarioPackageProcesses(ProcessTestCase):
    def test_creature_names_use_runtime_byte_limit_before_any_spawn(self):
        from process_harness import creature_package
        for boundary in ("character", "unused-archetype", "actor"):
            with self.subTest(boundary=boundary):
                package = creature_package(self, "name-limit-" + boundary, abilities=("fixture_focus_fear",))
                manifest = package / "scenario.toml"
                name = json.dumps(chr(0xe9) * 30 + "x", ensure_ascii=False)
                if boundary == "character":
                    path = manifest
                    source = path.read_text(encoding="utf-8").replace('name = "trainee"', 'name = ' + name, 1)
                    context = 'scenario.toml: character 1'
                elif boundary == "unused-archetype":
                    path = manifest
                    build = ('{ species = "human", name = ' + name + ', corpse_identity = "item.corpse.fixture.unused", faction = "neutral", '
                             'binding = "intellect", starting_skills = ["heavy_weaponry", "athletics"], restoration = "choose_again", nutrition = { kind = "exempt" }, hit_dice = [{ source = "racial" }] }')
                    source = path.read_text(encoding="utf-8").replace('archetypes = { ',
                                'archetypes = { "unused" = { creature = ' + build + ' }, ', 1)
                    context = 'scenario.toml: archetype "unused"'
                else:
                    path = package / "regions/1.toml"
                    source = path.read_text(encoding="utf-8").replace('name = "practice target"', 'name = ' + name, 1)
                    context = 'regions/1.toml: region 1, actor 2'
                path.write_text(source, encoding="utf-8", newline="\n")
                before = {p.relative_to(package): p.read_bytes() for p in package.rglob("*") if p.is_file()}
                result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                        capture_output=True, text=True, encoding="utf-8", timeout=15)
                self.assertNotEqual(result.returncode, 0)
                error = json.loads(result.stderr)["error"]
                self.assertEqual(error["code"], "scenario_invalid")
                self.assertIn(context, error["message"])
                self.assertIn("Creature name", error["message"])
                self.assertIn("60 bytes", error["message"])
                self.assertEqual(before, {p.relative_to(package): p.read_bytes()
                                         for p in package.rglob("*") if p.is_file()})

    def test_utf8_identity_byte_boundaries_survive_actual_restart(self):
        from process_harness import creature_package
        package = creature_package(self, "identity-boundaries", abilities=("fixture_focus_fear",))
        name, faction = chr(0xe9) * 30, chr(0xe9) * 40
        manifest = package / "scenario.toml"
        source = manifest.read_text(encoding="utf-8")
        original = 'name = "trainee", corpse_identity = "item.corpse.fixture.trainee", faction = "neutral"'
        self.assertIn(original, source)
        source = source.replace(original, 'name = ' + json.dumps(name, ensure_ascii=False)
                                + ', corpse_identity = "item.corpse.fixture.trainee", faction = '
                                + json.dumps(faction, ensure_ascii=False), 1)
        source = source.replace('ai_profiles = ', 'factions = { neutral = [], '
                                + json.dumps(faction, ensure_ascii=False) + ' = [] }\nai_profiles = ', 1)
        manifest.write_text(source, encoding="utf-8", newline="\n")
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, encoding="utf-8", timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr)
        for restart in (False, True):
            server = self.server(scenario=package, wizard=True, **({"seed": None} if restart else {}))
            wizard, _ = self.client(WIZARD_TOKEN, observe=True)
            start = len(wizard.transcript)
            ready = self.command(wizard, {"type": "wizard", "command": "creature inspect 1"})
            self.assertFalse(ready.get("error"), ready.get("error"))
            messages = [json.loads(line).get("message") for line in wizard.transcript[start:]
                        if line.startswith("{")]
            reports = [message["report"] for message in messages
                       if message and message["type"] == "creature_inspection"]
            self.assertEqual(len(reports), 1)
            self.assertEqual((reports[0]["name"], reports[0]["faction"]), (name, faction))
            self.assertIsNone(self.request(wizard, {"type": "save"})["error"])
            wizard.stop()
            server.stop()

    def test_authored_creature_stats_survive_actual_server_save_and_restart(self):
        package = self.directory / "creatures"
        shutil.copytree(ROOT / "scenarios/two-room", package)
        manifest = package / "scenario.toml"
        source = manifest.read_text(encoding="utf-8")
        build = ('creature = { species = "human", name = "arena trainee", corpse_identity = "item.corpse.fixture.arena-trainee", '
                 'faction = "neutral", binding = "intellect", starting_skills = ["heavy_weaponry", "athletics"], restoration = "choose_again", nutrition = { kind = "exempt" }, '
                 'hit_dice = [{ source = "racial" }, { source = "warrior" }] }, ')
        source = source.replace('characters = [{ ', 'characters = [{ ' + build)
        source += ('\n[creatures.species.human]\nbehavior = { disposition = "mean", idle = "explore", memory_ticks = 1000 }\nkind = "humanoid"\nattributes = { strength = 2, speed = 1, intellect = 2, willpower = 2, awareness = 1, presence = 1 }\nmelee = { skill = "heavy_weaponry", bonus = 0, wind_up = 60, recovery = 40, strikes = [{ offset = 0, check = { actor = "user", skill = { kind = "selected_weapon" }, against = { kind = "defense", defense = "physical" } }, on_success = [{ kind = "damage", damage = { kind = "components", components = [{ category = "impact", amount = { kind = "rolled", dice = { count = 1, sides = 6, bonus = 0 } } }] } }], on_failure = [], descriptors = [], riders = [] }] }\nmodifiers = [{ scope = "always", op = { kind = "grant_ability", ability = "spark_lance_fire" } }]\n')
        manifest.write_text(source, encoding="utf-8", newline="\n")
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, encoding="utf-8", timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr)
        server = self.server(scenario=package)
        player, initial = self.client()
        stats = initial["state"]["observation"]["combat"]["own_stats"]
        self.assertEqual(stats["attributes"]["strength"], 2)
        self.assertEqual(u64(stats["hit_dice"]["total"]), 2)
        self.assertIn("spark_lance_fire", content_ids(stats["abilities"]))
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        player.stop()
        server.stop()
        self.server(scenario=package, seed=None)
        player, restored = self.client()
        self.assertEqual(restored["state"]["observation"]["combat"]["own_stats"], stats)
        player.stop()
        text, _ = self.text_client()
        shown = text.command("stats")
        self.assertIn("Strength 2", shown)
        self.assertIn("Spark Lance (Fire)", shown)
        self.assertIn("tick 0.", text.command("look"))

    def test_fixture_rat_owned_type_and_source_survive_actual_restart(self):
        package = self.directory / "rat-build"
        shutil.copytree(ROOT / "scenarios/tests/generated-filler", package)
        manifest = package / "scenario.toml"
        source = manifest.read_text(encoding="utf-8")
        self.assertIn('species = "delver"', source)
        manifest.write_text(source.replace('species = "delver"', 'species = "cave_rat"', 1),
                            encoding="utf-8", newline="\n")
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, encoding="utf-8", timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr)
        server = self.server(scenario=package, wizard=True)
        wizard, initial = self.client(WIZARD_TOKEN, observe=True)
        stats = initial["state"]["observation"]["combat"]["own_stats"]
        self.assertEqual(stats["kind"]["id"], "animal")
        ready = self.command(wizard, {"type": "wizard", "command": "creature inspect 1"})
        self.assertFalse(ready.get("error"), ready.get("error"))
        messages = [json.loads(line).get("message") for line in wizard.transcript if line.startswith("{")]
        report = next(message["report"] for message in reversed(messages)
                      if message and message["type"] == "creature_inspection")
        self.assertEqual(report["stats"]["kind"]["id"], "animal")
        self.assertEqual(report["natural_attack"]["skill"]["id"], "light_weaponry")
        self.assertIsNone(self.request(wizard, {"type": "save"})["error"])
        wizard.stop()
        server.stop()
        self.server(scenario=package, wizard=True, seed=None)
        wizard, restored = self.client(WIZARD_TOKEN, observe=True)
        self.assertEqual(restored["state"]["observation"]["combat"]["own_stats"], stats)
        wizard.stop()

    def test_validator_rejects_flat_combat_profiles_at_all_actor_boundaries(self):
        for boundary in ["character", "archetype", "actor"]:
            with self.subTest(boundary=boundary):
                package = self.directory / ("removed-profile-" + boundary)
                shutil.copytree(ROOT / "scenarios/two-room", package)
                path = package / ("regions/1.toml" if boundary == "actor" else "scenario.toml")
                source = path.read_text(encoding="utf-8")
                if boundary == "character":
                    self.assertIn('characters = [{ ', source)
                    source = source.replace('characters = [{ ', 'characters = [{ combat = {}, ', 1)
                elif boundary == "archetype":
                    self.assertIn('"token" = { ', source)
                    source = source.replace('"token" = { ', '"token" = { combat = {}, ', 1)
                else:
                    source += '\n[[actors]]\nid = 2\nat = [2, 1, 0]\ncombat = {}\n'
                path.write_text(source, encoding="utf-8", newline="\n")
                before = {p.relative_to(package): p.read_bytes()
                          for p in package.rglob("*") if p.is_file()}
                result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                        capture_output=True, text=True, encoding="utf-8", timeout=15)
                self.assertNotEqual(result.returncode, 0, result.stdout)
                self.assertIn('unknown field `combat`', result.stderr)
                self.assertEqual(before, {p.relative_to(package): p.read_bytes()
                                          for p in package.rglob("*") if p.is_file()})

    def test_a_run_started_script_victory_is_immediate_and_survives_restart(self):
        # The engine decides no outcome; a package script can win at once.
        package = self.directory / "immediate-victory"
        shutil.copytree(ROOT / "scenarios/two-room", package)
        manifest = package / "scenario.toml"
        source = manifest.read_text(encoding="utf-8")
        build = ('creature = { species = "figure", name = "figure", corpse_identity = "item.corpse.fixture.figure", faction = "neutral", '
                 'binding = "intellect", starting_skills = ["heavy_weaponry", "athletics"], restoration = "choose_again", nutrition = { kind = "exempt" }, hit_dice = [{ source = "racial" }] }, ')
        source = source.replace('characters = [{ ', 'characters = [{ ' + build, 1)
        definitions = (ROOT / "scenarios/tests/interactions/scenario.toml").read_text(encoding="utf-8")
        figure = definitions.split("[creatures.species.figure]\n", 1)[1].split("\n[", 1)[0]
        source += "\n[creatures.species.figure]\n" + figure + "\n"
        source += ('\n[scripting]\nscripts = ["scripts/outcome.luau"]\n\n'
                   '[[scripting.hooks]]\non = "run_started"\nhandler = "outcome.start"\n')
        manifest.write_text(source, encoding="utf-8", newline="\n")
        (package / "scripts").mkdir()
        (package / "scripts/outcome.luau").write_text(
            "local outcome = {}\n\nfunction outcome.start(ctx, facts)\n    ctx:win()\nend\n\nreturn outcome\n",
            encoding="utf-8", newline="\n")
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, encoding="utf-8", timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr)
        server = self.server(scenario=package)
        player, initial = self.client()
        view = initial["state"]["observation"]
        self.assertFalse(view["ready"])
        self.assertTrue(view["combat"]["victory"])
        self.assertTrue(view["combat"]["terminal"])
        self.assertEqual(u64(view["combat"]["own_stats"]["hit_dice"]["total"]), 1)
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        player.stop()
        server.stop()
        self.server(scenario=package, seed=None)
        player, restored = self.client()
        self.assertEqual(restored["state"]["observation"]["combat"], view["combat"])
        player.stop()

    def test_authored_ability_sounds_and_script_doors_are_heard_around_a_corner(self):
        package = self.directory / "sounds"
        shutil.copytree(ROOT / "scenarios/tests/interactions", package)
        rules = load_rules(package / "rules.toml", self.bin / ("tor-scenario" + self.suffix))
        rules["abilities"].append({
            "id": "chant", "name": "Chant", "tags": [], "basic_attack": False, "sound": 4,
            "interaction": "non_hostile", "timing": {"source": {"kind": "fixed", "prepare": 100, "recover": 100}},
            "reach": {"kind": "self_only"}, "strikes": {"kind": "authored", "strikes": [{
                "offset": 0, "on_success": [{"kind": "heal", "amount": {"kind": "fixed", "amount": 1}}],
                "on_failure": [], "descriptors": [], "riders": []}]},
            "ai": {"priority": 1, "hostile": False, "minimum_resource_percent": 0, "range_preference": "any"}})
        (package / "rules.toml").write_text(toml_source(rules), encoding="utf-8", newline="\n")
        manifest = tomllib.loads((package / "scenario.toml").read_text(encoding="utf-8"))
        manifest["creatures"]["species"]["figure"]["modifiers"].append(
            {"scope": "always", "op": {"kind": "grant_ability", "ability": "chant"}})
        manifest["scripting"] = {"scripts": ["scripts/sounds.luau"], "hooks": [
            {"on": "waited", "handler": "sounds.open"},
            {"on": "heard", "anchor": "1/start", "handler": "sounds.note"}]}
        (package / "scenario.toml").write_text(toml_source(manifest), encoding="utf-8", newline="\n")
        (package / "scripts/sounds.luau").write_text(
            "local sounds = {}\n\nfunction sounds.open(ctx, facts)\n"
            "    ctx:set_door(ctx:anchor(\"1/gate\"), true)\nend\n\n"
            "function sounds.note(ctx, facts)\n    for _, fact in facts do\n"
            "        ctx:message(`{fact.sound} {fact.volume} {fact.actor ~= nil}`)\n"
            "    end\nend\n\nreturn sounds\n", encoding="utf-8", newline="\n")
        # Walls hide the door at (3, 0), which lies five steps around them.
        (package / "regions/1.toml").write_text(
            'id = 1\nname = "Bend"\nsize = [5, 3, 2]\nchamber = true\n'
            'walls = [[2, 0, 0], [2, 0, 1], [2, 1, 0], [2, 1, 1]]\n'
            'anchors = { start = [1, 1, 0], gate = [3, 0, 0] }\n'
            'doors = [{ id = 1, at = [3, 0, 0], open = false, height = 2 }]\n',
            encoding="utf-8", newline="\n")
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, encoding="utf-8", timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.server(scenario=package)
        player, initial = self.client()

        def heard():
            facts = []
            for line in player.transcript:
                message = (json.loads(line).get("message") or {}) if line.startswith("{") else {}
                body = (message.get("update") or {}).get("body") or {}
                if body.get("type") == "outcome":
                    facts.extend(told(body["facts"]["facts"]))
            return [(fact["perceived"]["sound"], fact["perceived"]["way"]) if fact["kind"] == "perceived"
                    else fact["segments"][0]["text"] for fact in facts]

        self.assertIsNone(self.act(player, {"type": "wait"}).get("error"))
        opened = [("door_opening", "south"), "door 0 false"]
        self.assertCountEqual(heard(), opened)
        self.assertIsNone(self.act(player, {"type": "use_ability", "id": "chant", "invocation": {
            "aim": {"kind": "actor_target", "target": initial["state"]["observation"]["self_target"]},
            "weapon": {"kind": "default"}}}).get("error"))
        # Its user is not told of its own noise; the script hears it in full.
        self.frame(player, lambda frame: "ability 4 true" in heard())
        self.assertCountEqual(heard(), [*opened, "ability 4 true"])
        player.stop()

    def test_crlf_validation_survives_lf_checkout_and_crlf_saved_restart(self):
        package = self.directory / "line-endings"
        shutil.copytree(ROOT / "scenarios/two-room", package)
        sources = {path: path.read_bytes().replace(b"\r\n", b"\n") for path in package.rglob("*.toml")}
        for path, source in sources.items():
            path.write_bytes(source.replace(b"\n", b"\r\n"))
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr)
        for path, source in sources.items():
            path.write_bytes(source)
        server = self.server(scenario=package)
        player, initial = self.client()
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        player.stop()
        server.stop()
        for path, source in sources.items():
            path.write_bytes(source.replace(b"\n", b"\r\n"))
        self.server(scenario=package, seed=None)
        _, restored = self.client()
        self.assertEqual(restored["state"]["observation"], initial["state"]["observation"])

    def validation_failure(self, package):
        before = {p.relative_to(package): p.read_bytes()
                  for p in package.rglob("*") if p.is_file()}
        result = subprocess.run(
            [self.bin / ("tor-scenario" + self.suffix), "validate", package],
            capture_output=True, text=True, encoding="utf-8", timeout=15)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(before, {p.relative_to(package): p.read_bytes()
                                 for p in package.rglob("*") if p.is_file()})
        error = json.loads(result.stderr)["error"]
        self.assertEqual(error["code"], "scenario_invalid")
        return error

    def test_region_and_generated_references_report_exact_source_values(self):
        cases = [
            ("portal", "two-room", "regions/1.toml", '"to" = "2/landing"', '"to" = "2/missing"', '"2/missing"', "portal anchor"),
            ("known-identity", "tests/items", "scenario.toml", 'known_identities = ["item.potion.healing"]', 'known_identities = ["item.potion.healing", "item.potion.missing"]', '"item.potion.missing"', "initial item identity"),
            ("zone", "two-room", "regions/1.toml", 'zone = "entry"', 'zone = "missing"', '"missing"', "zone"),
            ("generated-actor", "tests/generated-filler", "regions/2.toml", 'archetypes = ["rat"]', 'archetypes = ["rat", "missing"]', '"missing"', "archetype"),
            ("generated-item", "tests/generated-filler", "regions/2.toml", 'archetypes = ["coin"]', 'archetypes = ["coin", "missing"]', '"missing"', "archetype"),
            ("generated-ai", "tests/generated-filler", "regions/2.toml", 'ai = "wander"', 'ai = "missing"', '"missing"', "ai profile"),
            ("carrier", "tests/items", "regions/1.toml", 'id = 10, at = [1, 1, 0]', 'id = 10, at = [1, 1, 0], carried_by = 999', '999', "inventory owner"),
        ]
        for name, fixture, source, old, new, expected, diagnostic in cases:
            with self.subTest(reference=name):
                package = self.directory / name
                shutil.copytree(ROOT / "scenarios" / fixture, package)
                path = package / source
                text = path.read_text(encoding="utf-8")
                self.assertEqual(text.count(old), 1)
                text = '# Écho: "missing" and 999 are decoys.\n' + text.replace(old, new)
                path.write_bytes(text.encode("utf-8"))
                reference_line = next(line for line in text.splitlines() if new in line)
                line = text.splitlines().index(reference_line) + 1
                column = reference_line.index(new) + new.index(expected) + 1
                error = self.validation_failure(package)
                self.assertIn(diagnostic, error["message"].lower())
                self.assertIn(f"{source}:{line}:{column}", error["message"])

    def test_missing_identity_name_reports_its_declaration_without_blaming_a_valid_pool(self):
        package = self.directory / "missing-identity-name"
        shutil.copytree(ROOT / "scenarios/tests/items", package)
        manifest = package / "scenario.toml"
        text = manifest.read_text(encoding="utf-8")
        self.assertIn('name = "potion of healing"', text)
        manifest.write_bytes(text.replace('name = "potion of healing"', '# name is deliberately absent').encode("utf-8"))
        error = self.validation_failure(package)
        self.assertEqual(error["message"], 'scenario.toml: archetype "healing": Missing identity name for appearance pool')

    def test_manifest_references_report_the_exact_character_or_named_archetype_field(self):
        cases = [
            ("character-anchor", "two-room", '"anchor" = "1/start"',
             '"anchor" = "1/missing"', '"anchor" = ', "character 1", "anchor"),
            ("appearance-pool", "tests/items", 'appearance_pool = "potions"',
             'appearance_pool = "missing"', 'appearance_pool = ', "healing", "appearance pool"),
        ]
        for name, fixture, old, new, field, declaration, diagnostic in cases:
            with self.subTest(reference=name):
                package = self.directory / name
                shutil.copytree(ROOT / "scenarios" / fixture, package)
                manifest = package / "scenario.toml"
                text = manifest.read_text(encoding="utf-8")
                self.assertIn(old, text)
                text = '# Écho: "1/missing" and "missing" are decoys.\n' + text.replace(old, new)
                manifest.write_bytes(text.encode("utf-8"))
                reference_line = next(line for line in text.splitlines() if new in line)
                line = text.splitlines().index(reference_line) + 1
                column = reference_line.index(new) + len(field) + 1
                error = self.validation_failure(package)
                self.assertIn(diagnostic, error["message"].lower())
                self.assertIn(declaration, error["message"].lower())
                self.assertIn(f"scenario.toml:{line}:{column}", error["message"])

    def test_semantic_reference_diagnostic_locates_the_field_among_repeated_values(self):
        package = self.directory / "source-locations"
        shutil.copytree(ROOT / "scenarios/two-room", package)
        region = package / "regions/1.toml"
        add_subject_catalog(package)
        actor = (' { id = 3, at = [3, 1, 0], controller = "ai", '
                 'creature = ' + subject_build("Gárd", "item.corpse.fixture.guard-accent") + ', ai = "missing", '
                 'body = { cells = [[0, 0, 0]], eye = [1, 0, 0], mass = 91 } },')
        text = region.read_text(encoding="utf-8") + (
            '\n# ai = "missing" is a decoy, not the failing reference.\n'
            'actors = [\n'
            ' { id = 2, at = [2, 1, 0], controller = "external", '
            'creature = ' + subject_build("missing", "item.corpse.fixture.missing") + ' },\n'
            + actor + '\n]\n')
        region.write_bytes(text.encode("utf-8"))
        line = text.splitlines().index(actor) + 1
        column = actor.index('ai = "missing"') + len('ai = ') + 1
        before = {p.relative_to(package): p.read_bytes() for p in package.rglob("*") if p.is_file()}
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, encoding="utf-8", timeout=15)
        self.assertNotEqual(result.returncode, 0)
        error = json.loads(result.stderr)["error"]
        self.assertEqual(error["code"], "scenario_invalid")
        self.assertIn('Unknown actor AI profile "missing"', error["message"])
        self.assertIn("actor 3", error["message"])
        self.assertIn(f"regions/1.toml:{line}:{column}", error["message"])
        self.assertNotIn("body eye", error["message"], "reference validation keeps its precedence")
        self.assertEqual(before, {p.relative_to(package): p.read_bytes()
                                 for p in package.rglob("*") if p.is_file()})

    def test_failed_lazy_generated_declaration_keeps_its_source_diagnostic(self):
        package = self.directory / "infeasible-declaration"
        shutil.copytree(ROOT / "scenarios/tests/generated-filler", package)
        region = package / "regions/2.toml"
        text = region.read_text().replace("size = [24, 12, 1]", "size = [24, 1, 1]")
        text = text.replace("[0, 6, 0]", "[0, 0, 0]").replace("[23, 6, 0]", "[23, 0, 0]")
        text = text.replace("rooms = [3, 6]", "rooms = [1, 1]")
        text = text.replace("count = [1, 3]", "count = [10, 10]")
        text = "\n".join(line for line in text.splitlines() if not line.startswith("items =")) + "\n"
        region.write_bytes(text.encode())
        (package / "validation.json").unlink()
        before = {p.relative_to(package): p.read_bytes() for p in package.rglob("*") if p.is_file()}
        env = {key: value for key, value in os.environ.items()
               if key not in ["TOR_SPECTATOR_TOKEN", "TOR_WIZARD_TOKEN"]}
        result = subprocess.run(
            [self.bin / ("tor-server" + self.suffix), "--scenario", package,
             "--allow-unvalidated", "--seed", "42", "--listen", "127.0.0.1:0", "--save", self.save],
            env={**env, "TOR_SERVER_TOKEN": TOKEN}, capture_output=True, text=True, timeout=15)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("InvalidAction", result.stderr)
        self.assertIn("Region 2", result.stderr)
        self.assertIn("capacity", result.stderr)
        self.assertNotIn("StorageFailure", result.stderr)
        self.assertFalse(self.save.exists(), "failed startup must not create a save")
        self.assertEqual(before, {p.relative_to(package): p.read_bytes()
                                 for p in package.rglob("*") if p.is_file()})

    def test_lf_checkout_packages_start_and_resume_without_revalidation(self):
        for name in ["two-room", "tests/generated-filler"]:
            with self.subTest(package=name):
                package = self.directory / name.replace("/", "-")
                shutil.copytree(ROOT / "scenarios" / name, package,
                                ignore=shutil.ignore_patterns(".compiled"))
                self.assertFalse((package / ".compiled").exists(),
                                 "LF checkout must exercise source-only snapshot persistence")
                for path in package.rglob("*"):
                    if path.is_file() and path.suffix in [".toml", ".json"]:
                        path.write_bytes(path.read_bytes().replace(b"\r\n", b"\n"))
                before = {p.relative_to(package): p.read_bytes() for p in package.rglob("*") if p.is_file()}
                self.save = self.directory / (name.replace("/", "-") + ".db")
                server = self.server(scenario=package)
                player, initial = self.client()
                self.flush_save()
                player.stop()
                server.stop()
                self.assertEqual(before, {p.relative_to(package): p.read_bytes()
                                         for p in package.rglob("*") if p.is_file()})
                package.rename(package.with_name(package.name + "-unavailable"))
                server = self.server(seed=None)
                player, restored = self.client()
                self.assertDisclosedStateEqual(restored["state"], initial["state"])
                player.stop()
                server.stop()

    def test_validator_rejects_oversized_generated_counts_without_panicking_or_rewriting(self):
        package = self.directory / "oversized-pool"
        shutil.copytree(ROOT / "scenarios/tests/generated-filler", package)
        region = package / "regions/2.toml"
        text = region.read_text()
        self.assertIn("count = [1, 3]", text)
        region.write_text(text.replace("count = [1, 3]", "count = [4294967295, 4294967295]"))
        before = {p.relative_to(package): p.read_bytes() for p in package.rglob("*") if p.is_file()}
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, timeout=15)
        self.assertNotEqual(result.returncode, 0)
        self.assertNotIn("panicked at", result.stderr)
        error = json.loads(result.stderr)["error"]
        self.assertEqual(error["code"], "scenario_invalid")
        self.assertIn("Region 2", error["message"])
        self.assertIn("pools", error["message"])
        self.assertEqual({p.relative_to(package): p.read_bytes() for p in package.rglob("*") if p.is_file()}, before)

    def test_generated_comments_preserve_real_client_content_and_pinned_restart(self):
        observations, hashes, cell_keys = [], [], []
        self_targets, appearance_seeds = [], []
        for name, comment in [("original", ""), ("annotated", "# Author notes do not reroll content.\n")]:
            package = self.directory / name
            shutil.copytree(ROOT / "scenarios/tests/generated-filler", package)
            manifest = package / "scenario.toml"
            manifest.write_text(manifest.read_text().replace('anchor = "1/start"', 'anchor = "2/west"'))
            for region in [2, 3]:
                path = package / f"regions/{region}.toml"
                text = path.read_text().replace("count = [1, 3]", "count = [0, 0]")
                path.write_text((comment if region == 2 else "") + text)
            validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                       capture_output=True, text=True, timeout=15)
            self.assertEqual(validated.returncode, 0, validated.stderr)
            index = json.loads((package / "index.json").read_text())
            hashes.append(next(region["hash"] for region in index["regions"] if region["id"] == 2))
            self.save = self.directory / f"{name}.db"
            server = self.server(scenario=package, seed=42)
            player, initial = self.client()
            observation = initial["state"]["observation"]
            self_targets.append(observation["self_target"])
            appearance_seed = observation["self_appearance"]["seed"]
            self.assertRegex(appearance_seed, r"^p_[0-9a-f]{64}$")
            appearance_seeds.append(appearance_seed)
            cell_keys.append([cell["key"] for cell in observation["visible_cells"]])
            # Fresh saves have independent privacy salts; compare generated
            # content across them, but retain exact token equality on restart.
            content = {**observation, "visible_cells": [
                {key: value for key, value in cell.items() if key != "key"}
                for cell in observation["visible_cells"]]}
            # Compare the complete disclosed graph up to save-scoped identity:
            # aliases, occurrence order and every content field remain checked.
            targets = {}

            def normalize(value):
                if isinstance(value, dict):
                    return {key: normalize(child) for key, child in value.items()}
                if isinstance(value, list):
                    return [normalize(child) for child in value]
                if isinstance(value, str) and re.fullmatch(r"[aidp]_[0-9a-f]{64}", value):
                    return targets.setdefault(value, f"{value[:2]}reference-{len(targets)}")
                return value

            observations.append(normalize(content))
            self.flush_save()
            player.stop()
            server.stop()
            package.rename(self.directory / f"{name}-unavailable")
            server = self.server(seed=None)
            player, restored = self.client()
            self.assertDisclosedStateEqual(restored["state"], initial["state"])
            player.stop()
            server.stop()
        self.assertNotEqual(*hashes)
        self.assertNotEqual(*cell_keys)
        self.assertNotEqual(*self_targets)
        self.assertNotEqual(*appearance_seeds)
        self.assertEqual(*observations)

    def test_validator_reports_construction_references_without_rewriting_package(self):
        cases = [
            ('actor-ai', 'regions/1.toml',
             '\nactors = [{ id = 9, at = [3,1,0], controller = "ai", ai = "missing", creature = '
             + subject_build("guard", "item.corpse.fixture.guard") + ', body = { cells = [[0,0,0]], eye = [1,0,0], mass = 91 } }]\n',
             'regions/1.toml: region 1, actor 9: Unknown actor AI profile "missing"'),
            ('actor-body', 'regions/1.toml',
             '\nactors = [{ id = 9, at = [3,1,0], body = { cells = [[0,0,0]], eye = [1,0,0], mass = 91 } }]\n',
             'regions/1.toml: region 1, actor 9: Actor body eye must be one of its cells'),
            ('actor-archetype', 'regions/1.toml',
             '\nactors = [{ id = 9, at = [3,1,0], archetype = "missing" }]\n',
             'regions/1.toml: region 1, actor 9: Unknown archetype missing'),
            ('item-archetype', 'regions/2.toml',
             '\nitems = [{ id = 9, at = [1,1,0], archetype = "missing" }]\n',
             'regions/2.toml: region 2, item 9: Unknown archetype missing'),
        ]
        for name, source, edit, message in cases:
            with self.subTest(reference=name):
                package = self.directory / name
                shutil.copytree(ROOT / 'scenarios/two-room', package)
                if name == 'actor-ai':
                    add_subject_catalog(package)
                path = package / source
                text = path.read_text()
                if name == 'item-archetype':
                    text = '\n'.join(line for line in text.splitlines() if not line.startswith('items =')) + '\n'
                path.write_text(text + edit)
                if name != 'actor-body':
                    field = 'ai' if name == 'actor-ai' else 'archetype'
                    offset = text.count('\n') + edit[:edit.index(f'{field} = "missing"')].count('\n') + 1
                    column = edit.splitlines()[1].index(f'{field} = "missing"') + len(f'{field} = ') + 1
                    message = message.replace(f'{source}: ', f'{source}:{offset}:{column}: ', 1)
                before = {p.relative_to(package): p.read_bytes() for p in package.rglob('*') if p.is_file()}
                result = subprocess.run([self.bin / ('tor-scenario' + self.suffix), 'validate', package],
                                        capture_output=True, text=True, timeout=15)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(json.loads(result.stderr)['error'], {'code': 'scenario_invalid', 'operation': 'validate', 'message': message})
                self.assertEqual({p.relative_to(package): p.read_bytes() for p in package.rglob('*') if p.is_file()}, before)

    def test_validator_identifies_invalid_declarations_without_rewriting_package(self):
        cases = [
            ('faction', 'scenario.toml', '\nfactions = { guard = ["missing"] }\n',
             'scenario.toml:{line}:{column}: faction "guard": Invalid faction relationship'),
            ('profile', 'scenario.toml', '\nai_profiles = { guard = { care = false, '
             'equipment = false, loot = false, flee_percent = 101 } }\n',
             'scenario.toml: AI profile "guard": Invalid AI profile'),
            ('actor', 'regions/1.toml', '\nactors = [{ id = 9, at = [1,1,0], controller = "bad" }]\n',
             'regions/1.toml: region 1, actor 9: Invalid actor controller'),
            ('creature', 'regions/1.toml', '\nactors = [{ id = 9, at = [3,1,0], creature = '
             + subject_build("invalid", "item.corpse.fixture.invalid").replace('hit_dice = [{ source = "racial" }]', 'hit_dice = []') + ' }]\n',
             'regions/1.toml: region 1, actor 9: Authored creatures require 1 to 256 hit dice and at most 32 templates'),
        ]
        for name, source, edit, message in cases:
            with self.subTest(declaration=name):
                package = self.directory / name
                shutil.copytree(ROOT / 'scenarios/two-room', package)
                if name == 'creature':
                    add_subject_catalog(package)
                path = package / source
                path.write_text(path.read_text() + edit)
                if name == 'faction':
                    reference_line = edit.strip()
                    message = message.format(
                        line=path.read_text().splitlines().index(reference_line) + 1,
                        column=reference_line.index('"missing"') + 1)
                before = {p.relative_to(package): p.read_bytes() for p in package.rglob('*') if p.is_file()}
                result = subprocess.run([self.bin / ('tor-scenario' + self.suffix), 'validate', package],
                                        capture_output=True, text=True, timeout=15)
                self.assertNotEqual(result.returncode, 0)
                error = json.loads(result.stderr)['error']
                self.assertEqual(error, {'code': 'scenario_invalid', 'operation': 'validate', 'message': message})
                after = {p.relative_to(package): p.read_bytes() for p in package.rglob('*') if p.is_file()}
                self.assertEqual(after, before)

    def test_compiled_inheritance_and_overrides_survive_save_restart(self):
        package = self.directory / 'compiled-package'
        shutil.copytree(ROOT / 'scenarios/two-room', package)
        manifest = package / 'scenario.toml'
        text = manifest.read_text()
        original = '"token" = { identity = "item.misc.token", "name" = "copper token" }'
        self.assertIn(original, text)
        text = text.replace(original,
                            '"token" = { identity = "item.misc.token", name = "compiled coin", stackable = true, '
                            'properties = { quality = "fine" } }')
        text = text.replace('"turn_ticks" = 100, body =',
                            '"turn_ticks" = 100, creature = ' + subject_build("compiler hero", "item.corpse.fixture.compiler-hero") + ', body =')
        manifest.write_text(text.replace('mass = 80', 'mass = 91'))
        add_subject_catalog(package)
        region = package / 'regions/1.toml'
        text = region.read_text()
        start = text.index('items = ')
        region.write_text(text[:start] + '''items = [
            { id = 1, at = [1, 1, 0], archetype = "token", quantity = 3, properties = { quality = "ordinary" } },
            { id = 3, at = [1, 1, 0], archetype = "token", name = "named gift", stackable = false }
        ]
        ''')
        validated = subprocess.run([self.bin / ('tor-scenario' + self.suffix), 'validate', package],
                                   capture_output=True, text=True, timeout=15)
        self.assertEqual(validated.returncode, 0, validated.stderr)
        server = self.server(scenario=package)
        player, initial = self.client()
        observation = initial['state']['observation']
        self.assertEqual(u64(observation['combat']['max_hp']), 41)
        self.assertEqual(u64(observation['combat']['own_stats']['hit_dice']['total']), 1)
        items = {entry['item']['name']: entry['item'] for entry in observation['ground_items']}
        self.assertEqual(items['compiled coin']['quantity'], '3')
        self.assertEqual(items['named gift']['quantity'], '1')
        taken = self.act(player, {'type': 'take', 'item': items['compiled coin']['id'], 'quantity': '2'})
        self.assertIsNone(taken['error'])
        inventory = taken['state']['observation']['inventory']
        self.assertEqual([(item['name'], item['quantity']) for item in inventory], [('compiled coin', '2')])
        self.flush_save()
        player.stop()
        server.stop()
        self.server(scenario=package)
        resumed, restored = self.client()
        self.assertDisclosedStateEqual(restored['state'], taken['state'])
        self.assertEqual(restored['history'], taken['history'])
        dropped = self.act(resumed, {'type': 'drop', 'item': inventory[0]['id'], 'quantity': '1'})
        self.assertIsNone(dropped['error'])
        self.assertEqual(dropped['state']['observation']['inventory'][0]['quantity'], '1')

    def test_validator_stale_rejection_and_ordinary_startup(self):
        package = self.directory / 'package'
        shutil.copytree(ROOT / 'scenarios/two-room', package)
        env = {k:v for k,v in os.environ.items() if k not in ('TOR_WIZARD_TOKEN','TOR_SPECTATOR_TOKEN')}
        env['TOR_SERVER_TOKEN'] = TOKEN
        def start(*args):
            return subprocess.run([self.bin / ('tor-server' + self.suffix), *args,
                                   '--save', self.directory / 'game.db'], env=env,
                                  capture_output=True, text=True, timeout=15)
        # An edited manifest is stale when the package loads; an edited region
        # file when its region is built, which here is at the start.
        manifest = package / 'scenario.toml'
        original = manifest.read_bytes()
        manifest.write_bytes(original + b'\n# author revision\n')
        result = start('--scenario', package)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('unvalidated or stale', result.stderr)
        manifest.write_bytes(original)
        path = package / 'regions' / '1.toml'
        path.write_text(path.read_text() + '\n# author revision\n')
        result = start('--scenario', package)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('changed since', result.stderr)
        self.assertFalse((self.directory / 'game.db').exists())
        result = subprocess.run([self.bin / ('tor-scenario' + self.suffix), 'validate', package],
                                capture_output=True, text=True, timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr)
        certificate = json.loads(result.stdout)
        self.assertEqual(certificate['regions'], 2)
        self.assertIn('all authored regions', certificate['coverage'])
        server = self.launch('tor-server',
                                 ['--listen','127.0.0.1:0','--scenario',package,'--save',self.directory/'game.db'])
        address = json.loads(server.until(lambda line:line.startswith('{')))['address']
        client = self.launch('tor-client-headless', ['--connect', address])
        client.until(lambda line: '"type":"ready"' in line)
        client.child.stdin.write(json.dumps({"type": "act", "action": {"type": "wait"}}) + "\n")
        client.child.stdin.flush()
        ready = client.until(lambda line: '"type":"ready"' in line)
        self.assertIn('"type":"ready"', ready)
        client.stop(); server.stop()
        # Both regions were built at the start, so the save holds both region
        # files and resumes with the package gone.
        moved = self.directory / 'moved'
        package.rename(moved)
        server = self.launch('tor-server',
                                 ['--listen','127.0.0.1:0','--save',self.directory/'game.db'])
        address = json.loads(server.until(lambda line:line.startswith('{')))['address']
        client = self.launch('tor-client-headless', ['--connect', address])
        client.until(lambda line: '"type":"ready"' in line)
        client.child.stdin.write(json.dumps({"type": "act", "action": {"type": "wait"}}) + "\n")
        client.child.stdin.flush()
        ready = client.until(lambda line: '"type":"ready"' in line)
        self.assertIn('"type":"ready"', ready)
        client.stop(); server.stop()
        moved.rename(package)
        manifest = package / 'scenario.toml'
        manifest.write_text(manifest.read_text().replace('1/start', '1/missing'))
        invalid = subprocess.run([self.bin / ('tor-scenario' + self.suffix), 'validate', package],
                                 capture_output=True, text=True, timeout=15)
        self.assertNotEqual(invalid.returncode, 0)
        error = json.loads(invalid.stderr)['error']
        self.assertEqual(error['code'], 'scenario_invalid')
        self.assertIn('anchor', error['message'])


    def test_faction_and_asset_theme_references_keep_authored_source_identity(self):
        cases = [
            ('character-faction', 'tests/generated-filler', 'scenario.toml',
             'faction = "delvers"', 'faction = "m\\u0069ssing"', '"m\\u0069ssing"', 'faction'),
            ('archetype-faction', 'tests/generated-filler', 'scenario.toml',
             'faction = "vermin"', 'faction = "missing"', '"missing"', 'faction'),
            ('faction-enemy', 'tests/generated-filler', 'scenario.toml',
             'delvers = []', 'delvers = ["zmissing", "amissing"]', '"amissing"', 'faction'),
            ('asset-theme-key', 'tests/generated-filler', 'scenario.toml',
             'caves = ["terrain.floor.cave",', '"m\\u0069ssing" = ["terrain.floor.cave",', '"m\\u0069ssing"', 'theme'),
        ]
        cases.extend([
            ('actor-faction', 'tests/generated-filler', 'regions/1.toml',
             'anchors = { start = [2, 2, 0], east = [19, 2, 0] }',
             'anchors = { start = [2, 2, 0], east = [19, 2, 0] }\nactors = [{ id = 17, at = [4, 2, 0], creature = { species = "delver", name = "guard", corpse_identity = "item.corpse.fixture.guard", faction = "missing", binding = "intellect", starting_skills = ["heavy_weaponry", "athletics"], restoration = "choose_again", nutrition = { kind = "exempt" }, hit_dice = [{ source = "racial" }] } }]',
             '"missing"', 'faction'),
            ('default-character', 'tests/generated-filler', 'scenario.toml',
             'default_character = 1', 'default_character = 99', '99', 'selected character'),
        ])
        for name, fixture, source, old, new, expected, diagnostic in cases:
            with self.subTest(reference=name):
                package = self.directory / name
                shutil.copytree(ROOT / 'scenarios' / fixture, package)
                path = package / source
                text = path.read_text(encoding='utf-8')
                self.assertEqual(text.count(old), 1)
                text = '# Écho: "missing", "amissing", and "zmissing" are decoys.\n' + text.replace(old, new)
                path.write_bytes(text.encode('utf-8'))
                reference_line = next(line for line in text.splitlines() if new.splitlines()[-1] in line)
                line = text.splitlines().index(reference_line) + 1
                column = reference_line.index(expected) + 1
                error = self.validation_failure(package)
                self.assertIn(diagnostic, error['message'].lower())
                self.assertIn(f'{source}:{line}:{column}', error['message'])

    def test_explicit_character_selection_has_no_invented_manifest_location(self):
        package = self.directory / 'explicit-selection'
        shutil.copytree(ROOT / 'scenarios/tests/generated-filler', package)
        path = package / 'scenario.toml'
        text = path.read_text(encoding='utf-8').replace('default_character = 1', 'default_character = 99')
        path.write_bytes(text.encode('utf-8'))
        before = {p.relative_to(package): p.read_bytes() for p in package.rglob('*') if p.is_file()}
        env = {k: v for k, v in os.environ.items() if k not in ('TOR_WIZARD_TOKEN', 'TOR_SPECTATOR_TOKEN')}
        env['TOR_SERVER_TOKEN'] = TOKEN
        for selected in ('99', '98'):
            with self.subTest(selected=selected):
                save = self.directory / f'explicit-{selected}.db'
                result = subprocess.run([
                    self.bin / ('tor-server' + self.suffix), '--scenario', package,
                    '--allow-unvalidated', '--character', selected, '--save', save,
                ], capture_output=True, text=True, encoding='utf-8', env=env, timeout=15)
                self.assertNotEqual(result.returncode, 0)
                message = result.stderr
                self.assertIn('Unknown selected character ID', message)
                self.assertNotRegex(message, r'scenario\.toml:\d+:\d+')
                self.assertFalse(save.exists())
        self.assertEqual(before, {p.relative_to(package): p.read_bytes() for p in package.rglob('*') if p.is_file()})

    def test_invalid_creature_choices_take_precedence_over_missing_faction(self):
        package = self.directory / 'combat-priority'
        shutil.copytree(ROOT / 'scenarios/tests/generated-filler', package)
        path = package / 'scenario.toml'
        text = path.read_text(encoding='utf-8')
        self.assertIn('hit_dice = [{ source = "racial", purchases = [] }]', text)
        text = text.replace('hit_dice = [{ source = "racial", purchases = [] }]', 'hit_dice = []', 1)
        text = text.replace('faction = "delvers"', 'faction = "missing"', 1)
        path.write_bytes(text.encode('utf-8'))
        message = self.validation_failure(package)['message']
        self.assertIn('character 1', message)
        self.assertIn('require 1 to 256 hit dice', message)
        self.assertNotRegex(message, r'scenario\.toml:\d+:\d+')

    def test_empty_faction_catalog_and_zone_local_asset_themes_remain_valid(self):
        for name, old, new in [
            ('zone-local-themes', 'factions = { delvers = [], vermin = [] }', 'factions = { delvers = [], vermin = [] }'),
            ('empty-factions', 'factions = { delvers = [], vermin = [] }', 'factions = {}'),
        ]:
            with self.subTest(control=name):
                package = self.directory / name
                shutil.copytree(ROOT / 'scenarios/tests/generated-filler', package)
                path = package / 'scenario.toml'
                text = path.read_text(encoding='utf-8')
                self.assertEqual(text.count(old), 1)
                path.write_bytes(text.replace(old, new).encode('utf-8'))
                result = subprocess.run([self.bin / ('tor-scenario' + self.suffix), 'validate', package], capture_output=True, text=True, encoding='utf-8', timeout=15)
                self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == '__main__':
    unittest.main()
