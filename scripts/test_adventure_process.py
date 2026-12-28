"""The ordinary adventure interface through real server and text processes."""
import shutil
import subprocess
import threading
import tomllib
import unittest

from arena_matrix import toml_source

from process_harness import ProcessTestCase, ROOT, SPECTATOR_TOKEN
from scalar_wire import u64
from stream_relay import StreamRelay


class AdventureProcesses(ProcessTestCase):
    def test_rogue_watercourse_reaches_the_text_player(self):
        self.server(scenario="rogue", seed=2)
        player, _ = self.adventure()
        self.assertIn("scoured river limestone", self.say(player, "look"))

    def test_understone_passage_reveals_three_biomes(self):
        self.server(scenario="understone-passage", seed=7)
        player, _ = self.adventure()

        def look(surface, marks):
            description = self.say(player, "look")
            self.assertIn(surface, description)
            self.assertTrue(any(mark in description for mark in marks), description)

        look("pale limestone", ("folds of flowstone", "stalagmites", "stalactites"))
        for _ in range(7):
            self.say(player, "step east")
        look("charcoal basalt", ("basalt columns", "hardened lava drips", "ropy lava ridges"))
        for _ in range(5):
            self.say(player, "step east")
        self.assertIn("You go down.", self.say(player, "down"))
        look("dressed stone blocks", ("carved spirals", "carved wall panels", "recessed coffers"))
        self.assertIn("You go up.", self.say(player, "up"))
        look("charcoal basalt", ("basalt columns", "hardened lava drips", "ropy lava ridges"))

    def test_current_starter_help_is_read_only_for_player_and_spectator(self):
        package = self.directory / "help-package"
        shutil.copytree(ROOT / "scenarios/two-room", package)
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                   capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(validated.returncode, 0, validated.stdout + validated.stderr)
        self.server(scenario=package)
        player, _ = self.adventure()
        spectator, _ = self.adventure(SPECTATOR_TOKEN)
        self.flush_save()
        before = self.save.read_bytes()
        for client in (player, spectator):
            for _ in range(2):
                help_text = self.say(client, "help")
                for command in ("rattling blow <creature>", "measured cut <creature>",
                                "brace for impact", "spark lance fire <creature>",
                                "falter <creature>", "shell impact"):
                    self.assertIn(command, help_text)
                self.assertIn("if granted", help_text)
                for retired in ("power strike", "magic bolt", "fear <creature>"):
                    self.assertNotIn(retired, help_text)
        self.flush_save()
        self.assertEqual(self.save.read_bytes(), before)
        _, frame = self.client(SPECTATOR_TOKEN)
        self.assertEqual(frame["state"]["observation"]["tick"], "0")

    def test_ordinary_prose_examination_directional_travel_pickup_and_restart(self):
        server = self.server()
        player, welcome = self.adventure()
        self.assertIn("chamber of stone", welcome)
        self.assertIn("An open wooden door leads east.", welcome)
        self.assertNotIn("You are in control", welcome)
        self.assertNotIn("north", welcome)
        self.assertNotIn("south", welcome)
        self.assertNotIn("west", welcome)
        self.assertNotIn("Session tools", self.say(player, "help"))
        self.assertIn("copper token", welcome)
        for diagnostic in ("tick", "offset", "#1", "Branch:", "Ready."):
            self.assertNotIn(diagnostic, welcome)
        self.assertIn("worn spiral", self.say(player, "examine token"))
        self.assertEqual("You pick up the copper token.\n> ", self.say(player, "take it"))
        self.assertIn("You walk east.", self.say(player, "east"))
        self.assertEqual("You pick up the stone tablet.\n> ", self.say(player, "take tablet"))
        player.stop()
        server.stop()
        self.server()
        resumed, welcome = self.adventure()
        inventory = self.say(resumed, "inventory")
        self.assertIn("copper token", inventory)
        self.assertIn("stone tablet", inventory)
        self.assertNotIn("head toward", welcome)

    def test_approach_then_take_is_a_travel_request_and_ordinary_saved_actions(self):
        self.server()
        player, _ = self.adventure()
        # The tablet is in the next room, so arriving there describes it.
        fetched = self.say(player, "get tablet")
        self.assertTrue(fetched.startswith("You walk over to the stone tablet and pick it up.\nGallery\nYou are in "), fetched)
        observer, initial = self.client(SPECTATOR_TOKEN)
        self.assertEqual(initial["state"]["observation"]["tick"], '750')
        self.assertEqual([i["name"] for i in initial["state"]["observation"]["inventory"]], ["stone tablet"])
        self.assertEqual(initial["travel"]["phase"], "arrived")
        self.assertEqual(initial["travel"]["completed_steps"], "7")
        kinds = [h["content"]["type"] for h in initial["history"]]
        self.assertEqual(kinds, ["travel"] + ["action"] * 8)

    def test_moving_within_the_place_does_not_add_exits_and_get_token_is_one_response(self):
        self.server()
        player, _ = self.adventure()
        for _ in range(3):
            self.say(player, "step east")
        description = self.say(player, "look")
        self.assertIn("A copper token lies on the floor nearby; a stone tablet lies to the east.", description)
        self.assertIn("An open wooden door leads east.", description)
        self.assertNotIn("west", description)
        self.assertEqual("You can't see a way north.\n> ", self.say(player, "north"))
        self.assertEqual("You walk over to the copper token and pick it up.\n> ", self.say(player, "get token"))
        help_text = self.say(player, "help")
        for extra in ("wizard", "control", "step", "sync", "history", "Ready."):
            self.assertNotIn(extra, help_text)
        for command in ("go to exit", "go to start", "status", "brief, verbose"):
            self.assertIn(command, help_text)

    def test_waiting_for_another_player_stops_the_chain_without_another_request(self):
        self.server(scenario="advancement-owner")
        self.client(actor=2)  # This other controlled actor must take its own turn.
        observer, initial = self.client(observe=True)
        acknowledgements = []

        def capture(message):
            if message["type"] == "ack":
                acknowledgements.append(message)

        relay = StreamRelay(self.address, on_server_message=capture)
        self.addCleanup(relay.close)
        upstream = self.address
        self.address = relay.address
        try:
            text, _ = self.adventure()
        finally:
            self.address = upstream
        acknowledgements.clear()
        passage = self.say(text, "wait, then drop carried ration")
        self.assertEqual(len(acknowledgements), 1, "The chain submitted another request after WaitingOthers")
        self.assertEqual(passage, "Time passes.\n> ")
        after = self.request(observer, {"type": "snapshot"})
        self.assertEqual(after["state"]["observation"]["inventory"], initial["state"]["observation"]["inventory"])
        self.assertEqual(after["intentions"], [])
        self.assertFalse(after["state"]["observation"]["ready"])

    def test_a_turn_ends_before_the_next_command_and_spectators_cannot_act(self):
        self.server()
        player, _ = self.adventure()
        spectator, _ = self.adventure(SPECTATOR_TOKEN)
        self.flush_save()
        before = self.save.read_bytes()
        self.assertIn("read-only", self.say(spectator, "take tablet"))
        self.assertEqual(self.save.read_bytes(), before)
        # Typed ahead, the next command waits for the whole turn.
        self.send(player, "take tablet")
        self.send(player, "inventory")
        told = player.until(lambda line: "You are carrying" in line)
        taken = told.index("You walk over to the stone tablet and pick it up.")
        self.assertLess(taken, told.index("You are carrying a stone tablet."))
        # The spectator is told what the player did.
        spectator.until(lambda line: "pick up a stone tablet" in line)
        observer, initial = self.client(SPECTATOR_TOKEN)
        self.assertEqual(initial["travel"]["phase"], "arrived")

    def test_directional_interruption_is_one_narrative_response(self):
        self.server(scenario="text-adventure-hazard")
        player, _ = self.adventure()
        self.assertEqual(
            "You set off east. A figure comes into view to the east, and you stop warily.\n> ",
            self.say(player, "go east, then wait"),
        )
        _, state = self.client(SPECTATOR_TOKEN)
        self.assertEqual(state["travel"]["phase"], "hazard")
        self.assertEqual(state["travel"]["completed_steps"], "1")
        self.assertFalse(state["state"]["observation"]["ready"])
        self.assertFalse(any(h["content"].get("action", {}).get("type") == "wait" for h in state["history"]))

    def test_rotated_approach_and_stairs_use_ordinary_backend_routes(self):
        self.server(scenario="portal-geometry")
        player, welcome = self.adventure()
        self.assertIn("chamber of stone", welcome)
        self.assertIn("made of stone", self.say(player, "examine walls"))
        fetched = self.say(player, "get tablet")
        self.assertTrue(fetched.startswith("You walk over to the stone tablet and pick it up.\n"), fetched)
        # The first token is told plainly, a second one as another.
        self.assertIn("A copper token lies on the floor nearby; another copper token lies to the south.", fetched)
        self.assertIn("You go down.", self.say(player, "down"))
        self.assertIn("You go up.", self.say(player, "up"))
        observer, state = self.client(SPECTATOR_TOKEN)
        self.assertEqual(state["state"]["observation"]["tick"], '550')
        self.assertEqual([i["name"] for i in state["state"]["observation"]["inventory"]], ["stone tablet"])
        for hidden in ("Upper gallery", "offset", "region", "quarter_turns"):
            self.assertNotIn(hidden, "\n".join(player.transcript))

    def test_wide_join_direction_then_approach_works_without_region_names(self):
        self.server(scenario="wide-join")
        player, _ = self.adventure()
        self.assertIn("You walk east.", self.say(player, "east"))
        self.assertEqual("You walk over to the stone tablet and pick it up.\n> ", self.say(player, "get tablet"))
        _, state = self.client(SPECTATOR_TOKEN)
        self.assertEqual(state["state"]["observation"]["tick"], '650')
        self.assertNotIn("East space", "\n".join(player.transcript))

    def test_new_actor_interrupts_and_arrival_does_not_override_pickup_caution(self):
        # Each variant gets a separate save/server via a subtest-owned test instance.
        for package, expected_phase in (("text-adventure-hazard", "hazard"), ("text-adventure-arrival-hazard", "arrived")):
            with self.subTest(package=package):
                self.setUp()
                server = self.server(scenario=package)
                player, welcome = self.adventure()
                self.assertNotIn("figure", welcome)
                interrupted = self.say(player, "take tablet, then wait")
                self.assertIn("figure comes into view to the east", interrupted)
                self.assertIn("picking it up", interrupted)
                self.assertNotIn("and pick it up", interrupted)
                observer, state = self.client(SPECTATOR_TOKEN)
                self.assertEqual(state["travel"]["phase"], expected_phase)
                self.assertEqual(state["travel"]["completed_steps"], "1")
                self.assertEqual(state["state"]["observation"]["inventory"], [])
                self.assertFalse(any(h["content"].get("action", {}).get("type") == "wait" for h in state["history"]))
                self.assertIn("The figure is", self.say(player, "examine figure"))
                for process in (player, observer, server): process.stop()

    def test_clarification_is_free_and_wizard_rewind_clears_pending_pickup(self):
        self.server(wizard=True, scenario="text-adventure-clarification")
        wizard = self.wizard()
        held = threading.Event()
        release = threading.Event()
        pending = []

        def hold_pending_travel(message):
            if message["type"] != "update" or pending:
                return
            update = message["update"]
            if update["body"]["type"] == "travel" and update["body"]["status"]["phase"] == "active":
                pending.append(update)
                held.set()
                if not release.wait(15):
                    raise AssertionError("Test did not release the pending travel envelope")

        upstream = self.address
        relay = StreamRelay(upstream, on_server_message=hold_pending_travel)
        self.addCleanup(relay.close)
        self.addCleanup(release.set)
        self.address = relay.address
        try:
            player, _ = self.adventure()
        finally:
            self.address = upstream
        old_branch = self.request(wizard, {"type": "snapshot"})["branch"]
        self.flush_save()
        before = self.save.read_bytes()
        question = self.say(player, "take thing")
        self.assertIn("Which do you mean, the copper token or the stone tablet?", question)
        self.assertNotIn("#", question)
        self.assertEqual(before, self.save.read_bytes())
        self.assertIn("You pick up the copper token", self.say(player, "1"))
        self.send(player, "take tablet")
        try:
            # Stdin submission alone does not establish pending old-branch work.
            # Hold its first admitted travel envelope before Text can reach the
            # destination and submit the compound pickup.
            self.assertTrue(held.wait(15), "Text never established pending travel")
            self.assertEqual(pending[0]["branch"], old_branch)
            self.assertEqual(pending[0]["body"]["status"]["completed_steps"], "0")
            # The relay holds Text's presentation, not authoritative travel.
            # Let that travel settle before the one fresh-context rewind; Text
            # still cannot consume Arrived and submit its pending pickup.
            arrived = self.frame(wizard, lambda frame:
                (frame.get("travel") or {}).get("id") == pending[0]["body"]["status"]["id"]
                and frame["travel"]["phase"] == "arrived")
            self.assertEqual(arrived["travel"]["completed_steps"], "7")
            at_destination = self.request(wizard, {"type": "observe"})
            self.assertIsNone(at_destination["error"])
            self.assertFalse(any(row["name"] == "stone tablet"
                                 for row in at_destination["state"]["observation"]["inventory"]))
            rewound = self.wizard_command(wizard, "rewind initial")
            self.assertNotEqual(rewound["branch"], old_branch)
            self.assertEqual(rewound["state"]["observation"]["tick"], "0")
        finally:
            release.set()
        # The existing client must consume the replacement scene and forget its
        # pending pickup before another read-only command or fresh attachment.
        player.until(lambda line: line == "*** WIZARD GAME — permanently marked ***")
        player.until(lambda line: line == "> ")
        self.assertIn("empty-handed", self.say(player, "inventory"))
        observer, state = self.client(SPECTATOR_TOKEN)
        self.assertEqual(state["branch"], rewound["branch"])
        self.assertEqual(state["state"]["observation"]["tick"], '0')
        self.assertIsNone(state["travel"])
        self.assertEqual(state["state"]["observation"]["inventory"], [])
        self.assertEqual(relay.errors, [])
        # Fresh attachment cannot inherit an old client's compound intent.
        player.stop()
        resumed, _ = self.adventure()
        self.assertIn("empty-handed", self.say(resumed, "inventory"))

    def test_multi_command_sentence_chains_in_real_process(self):
        self.server()
        player, _ = self.adventure()
        response = self.say(player, "examine token. take it. east")
        self.assertIn("worn spiral", response)
        self.assertIn("You pick up the copper token.", response)
        self.assertIn("You walk east.", response)

    def test_expanded_if_interactions_in_real_process(self):
        self.server()
        player, _ = self.adventure()
        # Diagnose
        self.assertIn("You feel fine.", self.say(player, "diagnose"))
        # Read
        self.assertIn("worn spiral", self.say(player, "read copper token"))
        self.assertIn("There's nothing written on the floor.", self.say(player, "read floor"))
        # Command repetition with again and g
        self.assertIn("Time passes.", self.say(player, "wait"))
        self.assertIn("Time passes.", self.say(player, "again"))
        self.assertIn("Time passes.", self.say(player, "g"))
        # Ditransitive put on floor
        self.assertIn("You pick up the copper token.", self.say(player, "take copper token"))
        self.assertIn("You drop the copper token.", self.say(player, "put copper token on floor"))
        # What the game has no rules for is refused in the world's terms.
        self.assertIn("No one here seems inclined to talk.", self.say(player, "talk to myself"))

    def test_conversation_idioms_and_questions_in_real_process(self):
        self.server()
        player, _ = self.adventure()
        # Words the game doesn't know get a suggestion, not a shrug.
        self.assertIn('Did you mean "examine"?', self.say(player, "examin token"))
        # Questions about where and what are answered.
        self.assertIn("Ways on:", self.say(player, "exits"))
        self.assertIn("Entry chamber", self.say(player, "where am i"))
        self.assertIn("You could", self.say(player, "what now"))
        self.assertIn("What's done is done", self.say(player, "undo"))
        self.assertIn("A hollow voice", self.say(player, "xyzzy"))
        # A question for what's missing is answered by naming it.
        self.assertEqual("What do you want to take?\n> ", self.say(player, "take"))
        self.assertIn("You pick up the copper token.", self.say(player, "the token"))
        # Commas join commands, and a particle may follow its object.
        chained = self.say(player, "inventory, put the token down")
        self.assertIn("You are carrying a copper token.", chained)
        self.assertIn("You drop the copper token.", chained)
        # "again" after a whole command changes nothing about it.
        self.assertIn("You pick up the copper token.", self.say(player, "take the token again"))
        # What take all leaves behind is the player's setting.
        self.assertIn("Take all leaves corpses where they lie", self.say(player, "options"))
        self.assertIn("gathers everything", self.say(player, "all skips nothing"))
        # Back the way you came.
        self.assertIn("You walk east.", self.say(player, "east"))
        back = self.say(player, "back")
        self.assertTrue(back.startswith("You make your way back to Entry chamber."), back)
        self.assertIn("Saved.", self.say(player, "save"))

    def test_a_fight_is_fought_on_and_a_win_is_told_with_an_account(self):
        self.server(scenario="dungeon-loop")
        player, _ = self.adventure()
        # The one foe in sight is the one fought, until it falls.
        fought = self.say(player, "fight")
        self.assertIn("(the ruin guard)", fought)
        self.assertIn("falls dead", fought)
        self.assertNotIn("couldn't be done", fought)
        for mechanic in ("tick", "Basic Melee", "use Attack"):
            self.assertNotIn(mechanic, fought)
        # Take all gathers the gear and leaves the body, saying so.
        taken = self.say(player, "take all")
        self.assertIn("dawn seal", taken)
        self.assertIn("You leave the ruin guard corpse where it lies.", taken)
        won = self.say(player, "go to the exit")
        self.assertIn("You have done it!", won)
        self.assertIn("*** You have won ***", won)
        self.assertIn("You made it out. This session recorded", won)
        self.assertIn("goals attempted", won)
        self.assertIn("observed HP loss", won)
        self.assertNotIn("***", self.say(player, "look"))

    def test_a_death_is_told_once_with_an_account(self):
        self.server(scenario="dungeon-death")
        observer, initial = self.client(SPECTATOR_TOKEN)
        initial_hp = u64(initial["state"]["observation"]["combat"]["hp"])
        self.assertGreater(initial_hp, 1)
        health = []

        def disclosed_health(message):
            if message["type"] == "snapshot":
                view = message["snapshot"]["state"]["observation"]
            elif message["type"] == "update":
                body = message["update"]["body"]
                if body["type"] not in ("observation", "observation_delta"):
                    return
                view = body["state"]
                if body["type"] == "observation":
                    view = view["observation"]
            else:
                return
            if view.get("combat") is not None:
                health.append(u64(view["combat"]["hp"]))
                if len(health) > 128:
                    raise AssertionError("Unbounded death-account observation stream")

        upstream = self.address
        relay = StreamRelay(upstream, on_server_message=disclosed_health)
        self.addCleanup(relay.close)
        self.address = relay.address
        try:
            player, _ = self.adventure()
        finally:
            self.address = upstream
        told = ""
        for _ in range(6):
            told += self.say(player, "attack")
            if "You have died" in told:
                break
        self.assertEqual(told.count("*** You have died ***"), 1, told)
        self.assertRegex(told, r"You fell in the [^.;]+\. This session recorded 1 goal attempted,")
        final = self.request(observer, {"type": "snapshot"})["state"]["observation"]["combat"]
        self.assertTrue(final["dead"])
        self.assertEqual(u64(final["hp"]), 0)
        self.assertEqual(relay.errors, [])
        self.assertEqual(relay.repairs, 0, "A replacement snapshot would reset the local account")
        self.assertEqual((health[0], health[-1]), (initial_hp, 0))
        # Observe the exact ordered Health delivered to Text, so any recovery
        # or maximum change cannot be mistaken for one initial-to-final loss.
        losses = sum(max(before - after, 0) for before, after in zip(health, health[1:]))
        self.assertGreater(losses, 1)
        self.assertIn(f"{losses} points of observed HP loss", told)
        self.assertNotIn("***", self.say(player, "look"))
        self.assertIn("start a new game", self.say(player, "restart"))

    def test_conversational_clarification_and_pronouns_in_real_process(self):
        self.server(wizard=True, scenario="text-adventure-clarification")
        player, _ = self.adventure()
        # 1. Things that can be told apart need a choice; asking takes no time.
        question = self.say(player, "take thing")
        self.assertIn("Which do you mean, the copper token or the stone tablet?", question)
        # 2. An answer that fits nothing asks again without forgetting.
        invalid = self.say(player, "gold")
        self.assertIn("Please choose the copper token or the stone tablet", invalid)
        # 3. An ordinal answers it.
        self.assertIn("You pick up the copper token.", self.say(player, "the first one"))
        # 4. Alike things need no choice: either copper token will do.
        self.assertIn("You pick up the copper token.", self.say(player, "take token"))
        # 5. A plural names them all, and "them" refers back to them.
        self.assertIn("You drop the two copper tokens.", self.say(player, "drop tokens"))
        self.assertIn("You pick up the two copper tokens.", self.say(player, "take them"))
        # 6. "It" is the last thing mentioned.
        self.say(player, "examine tablet")
        self.assertIn("You walk over to the stone tablet and pick it up.", self.say(player, "take it"))

    def test_session_commands_and_sensory_in_real_process(self):
        self.server()
        player, _ = self.adventure()
        # Sensory inspection
        # The place's own sound and smell, the same each time.
        listen = self.say(player, "listen")
        self.assertTrue(listen.endswith(".\n> ") and "can't" not in listen, listen)
        self.assertEqual(listen, self.say(player, "listen"))
        smell = self.say(player, "smell")
        self.assertTrue(smell.endswith(".\n> ") and "can't" not in smell, smell)
        # Architectural examination
        self.assertIn("walls are made of stone", self.say(player, "examine walls"))
        self.assertIn("floor is made of stone", self.say(player, "examine floor"))
        # Places command: shows visible anchors
        places_out = self.say(player, "places")
        self.assertIn("1. Entry chamber (in sight)", places_out)
        # Name place by index
        self.say(player, "name 1 Vault of Whispers")
        self.assertIn("1. Vault of Whispers (in sight)", self.say(player, "places"))
        # Note command
        self.say(player, "note The shadows gather near the portal")
        _, state = self.client(SPECTATOR_TOKEN)
        # Verify the note was recorded authoritatively
        kinds = [h["content"]["type"] for h in state["history"]]
        self.assertIn("annotation", kinds)
        # Save command executes clean barrier request
        self.assertEqual("Saved.\n> ", self.say(player, "save"))

    def test_first_dungeon_room_1_presentation_and_exit_travel(self):
        self.server()
        player, welcome = self.adventure()
        # Volumetric actor unification: observer's own multi-cell body is omitted from room entity listings
        self.assertNotIn("You see yourself above you", welcome)
        self.assertNotIn("You see yourself at your feet", welcome)
        self.assertNotIn("delver", welcome)
        # Geometry-derived exits & spatial synthesis
        self.assertIn("chamber of stone", welcome)
        self.assertIn("An open wooden door leads east.", welcome)
        # Directional navigation into Region 2 (Broken gallery)
        walk_east = self.say(player, "east")
        self.assertIn("You walk east.", walk_east)
        # In Region 2, Broken gallery is presented and includes an exit back west
        self.assertIn("An open wooden door leads west.", walk_east)
        # Moving back west through portal
        walk_west = self.say(player, "west")
        self.assertIn("You walk west.", walk_west)

    def test_a_fight_is_told_blow_by_blow_and_the_corpse_can_be_taken(self):
        # Regression: after a fight, "take corpse" walked over and then gave
        # up because the character was still recovering. Isolate this from the
        # separately tested new-hostile interruption: changed dice must not make
        # a later guardian enter view during the corpse-pickup journey.
        package = self.directory / "scout-pickup"
        shutil.copytree(ROOT / "scenarios/first-dungeon", package,
                        ignore=shutil.ignore_patterns(".compiled"))
        scouts = 0
        for path in (package / "regions").glob("*.toml"):
            region = tomllib.loads(path.read_text(encoding="utf-8"))
            if "actors" in region:
                region["actors"] = [actor for actor in region["actors"]
                                    if actor.get("archetype") == "dungeon.scout"]
                scouts += len(region["actors"])
                path.write_text(toml_source(region), encoding="utf-8", newline="\n")
        self.assertEqual(scouts, 1)
        # The fight must reach a corpse, so the scout keeps its authored
        # 25% flee threshold rather than losing its nerve to a heavy blow.
        manifest = package / "scenario.toml"
        scavenger = 'flee_percent = 25 }, kind = "humanoid", subtypes = ["goblinoid"]'
        source = manifest.read_text(encoding="utf-8")
        self.assertEqual(source.count(scavenger), 1)
        manifest.write_text(source.replace(
            scavenger, scavenger.replace("flee_percent = 25", "flee_percent = 25, bravery = 100")),
            encoding="utf-8", newline="\n")
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix),
                                    "validate", package], capture_output=True,
                                   text=True, encoding="utf-8", timeout=20)
        self.assertEqual(validated.returncode, 0, validated.stderr)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        player, welcome = self.adventure()
        self.assertIn("ruin scout", welcome)
        self.assertEqual(
            "You set off east, but the way is blocked.\n> ",
            self.say(player, "east"),
        )
        fight = []
        for _ in range(12):
            fight.append(self.say(player, "attack scout"))
            if "falls dead" in fight[-1]:
                break
        told = "".join(fight)
        self.assertIn("falls dead", told)
        for mechanic in ("tick", "must wait", "act again", "preparation", "Recovering"):
            self.assertNotIn(mechanic, told)
        # Each turn is one passage ending with the prompt.
        for passage in fight:
            self.assertTrue(passage.endswith("> "), passage)
            self.assertEqual(passage.count("> "), 1, passage)
        # The corpse lies in the next room's doorway, so that room follows.
        taken = self.say(player, "take corpse")
        self.assertTrue(taken.startswith("You walk over to the ruin scout corpse and pick it up.\n"), taken)
        self.assertIn("ruin scout corpse", self.say(player, "inventory"))

        from status_condition_package import checkpoint
        observer, frame = self.client(observe=True)
        visible, = [row for row in frame["state"]["observation"]["inventory"] if row.get("corpse")]
        self.assertNotIn("death_tick", visible["corpse"])
        player.stop()
        observer.stop()
        owner, _ = self.client()
        saved = checkpoint(self, owner)
        body, = [record for record in saved["items"].values() if record["corpse"]]
        self.assertGreater(body["corpse"]["actor"], 0)
        self.assertLessEqual(body["corpse"]["death_tick"], saved["tick"])
        self.assertNotIn("actor", body["spec"]["properties"])
        self.assertNotIn("death_tick", body["spec"]["properties"])
        owner.stop()
        server.stop()
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, scenario="items", seed=None)
        owner, restored = self.client()
        self.assertIn(visible, restored["state"]["observation"]["inventory"])
        self.assertEqual(checkpoint(self, owner)["items"], saved["items"])

    def test_rooms_are_described_from_their_extent_and_doors_are_their_ways(self):
        self.server()
        player, welcome = self.adventure()
        self.assertRegex(welcome, r"You are in a small, \w+ chamber of stone\. \S")
        self.assertNotIn("Stone Hall", welcome)
        # Atmosphere is fixed for the place.
        room = next(line for line in welcome.split("\n") if line.startswith("You are in"))
        self.assertIn(room, self.say(player, "look"))
        # Through the open door, into the other room, and back.
        arrived = self.say(player, "east")
        self.assertIn("You walk east.", arrived)
        self.assertIn("An open wooden door leads west.", arrived)
        self.assertIn("You walk west.", self.say(player, "west"))
        self.assertIn("You walk over to the wooden door and close it.", self.say(player, "close door"))
        self.assertEqual("The wooden door to the east is closed.\n> ", self.say(player, "east"))

    def test_places_are_told_in_prose_and_named_briefly_when_seen_before(self):
        self.server()
        player, welcome = self.adventure()
        self.assertIn("A copper token lies at your feet; a stone tablet lies to the east.", welcome)
        for listing in ("You see", "You can head"):
            self.assertNotIn(listing, welcome)
        room = next(line for line in welcome.split("\n") if line.startswith("You are in"))
        there = self.say(player, "east")
        self.assertTrue(there.startswith("You walk east.\nGallery\nYou are in "), there)
        self.assertIn("An open wooden door leads west.", there)
        # Back in a place already described: its name, ways and contents.
        back = self.say(player, "west")
        self.assertEqual(
            "You walk west.\nEntry chamber\nAn open wooden door leads east.\n"
            "A copper token lies on the floor nearby; a stone tablet lies to the east.\n> ",
            back,
        )
        # Looking describes it in full, with the same atmosphere as before.
        self.assertIn(room, self.say(player, "look"))
        self.assertIn("every time", self.say(player, "verbose"))
        self.say(player, "east")
        self.assertIn(room, self.say(player, "west"))
        # A remembered place can be gone back to by name.
        self.say(player, "brief")
        self.say(player, "east")
        back = self.say(player, "go to entry chamber")
        self.assertTrue(back.startswith("You make your way back to Entry chamber.\nEntry chamber\nAn open wooden door leads east."), back)
        self.assertEqual("You're already in Entry chamber.\n> ", self.say(player, "go to Entry chamber"))

    def test_directions_cross_open_ground_without_walls(self):
        self.server(scenario="streaming-corridor")
        player, welcome = self.adventure()
        self.assertIn("Open ground stretches beyond your view on every side.", welcome)
        # The walk continues beyond the current view until something comes into sight.
        self.assertEqual(
            "You set off east. A warden comes into view to the east, and you stop warily.\n> ",
            self.say(player, "east"),
        )
        # The same open place throughout: no new description on arrival.
        back = self.say(player, "west")
        self.assertTrue(back.startswith("You walk west"), back)
        self.assertNotIn("You are in", back)

    def test_a_two_cell_body_steps_past_a_doorway_corner(self):
        # Regression: a two-cell body needed both sides of a diagonal clear,
        # so from beside the wall it couldn't step into the doorway, and
        # journeys past the corner stopped "blocked".
        self.server(wizard=True, scenario="first-dungeon")
        wizard = self.wizard()
        self.wizard_command(wizard, "teleport 1 1 6 1 0")
        player, _ = self.adventure()
        stepped = self.say(player, "step se")
        # Through the doorway's portal, into the next room.
        self.assertTrue(stepped.startswith("You step southeast.\nBroken gallery\n"), stepped)


    def test_stairs_are_taken_wherever_they_lead(self):
        # Regression: stairs that lead up diagonally said "Stairs lead up",
        # but `up` couldn't find a way there.
        self.server(scenario="diagonal-stairs")
        player, welcome = self.adventure()
        self.assertIn("Stairs lead up.", welcome)
        climbed = self.say(player, "up")
        # The landing has no name, so it's titled by what it is.
        self.assertRegex(climbed, r"^You go up\.\n[A-Z][^\n]*\nYou are in ")
        self.assertIn("Stairs lead down.", climbed)
        self.assertTrue(self.say(player, "down").startswith("You go down.\n"))

if __name__ == "__main__":
    unittest.main()
