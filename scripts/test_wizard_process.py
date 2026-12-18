"""Wizard acceptance through the actual server, text client and native ASCII window."""
import os
import shutil
import subprocess
import unittest

from process_harness import ProcessTestCase, TOKEN, SPECTATOR_TOKEN, WIZARD_TOKEN, load_fixture, non_graphical, spawned_actor


class WizardProcesses(ProcessTestCase):
    graphical = True

    def text(self, token=WIZARD_TOKEN, actor=1):
        client = self.launch("tor-client-text", ["--script", "--connect", self.address, "--actor", actor], token=token)
        welcome = client.until(lambda line: line == "Ready.")
        return client, welcome

    def spectator(self, capture=None):
        args = ["--connect", self.address, "--automation"]
        if capture:
            args += ["--capture", capture]
        client = self.launch("tor-client-ascii", args, token=SPECTATOR_TOKEN)
        frame = self.ascii_frame(client, lambda f: f["state"] is not None and not f["busy"])
        self.assertTrue(frame["window_open"])
        return client, frame

    @non_graphical
    def test_rewind_and_resume_across_a_mixed_recipe_pickup(self):
        from process_harness import package_path
        package = self.directory / "arrow-rewind"
        shutil.copytree(package_path("items"), package)
        manifest = package / "scenario.toml"
        source = manifest.read_text(encoding="utf-8").replace("[archetypes.arrow]", "[items.arrow]")
        manifest.write_text(source + '\n[item_recipes.loot]\ndefinition = "arrow"\n', encoding="utf-8")
        region = package / "regions/1.toml"
        source = region.read_text(encoding="utf-8").replace(
            'archetype = "arrow", quantity = 5', 'archetype = "loot", quantity = 5')
        region.write_text(source, encoding="utf-8")
        subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                       check=True, capture_output=True)
        server = self.server(wizard=True, scenario=package)
        wizard, _ = self.text()
        observer, initial = self.client(observe=True)

        def arrows(frame):
            return {row["item"]["quantity"]: row["item"]["id"]
                    for row in frame["state"]["observation"]["ground_items"]
                    if row["item"]["name"] == "arrow"}

        def snapshot():
            return self.request(observer, {"type": "snapshot"})

        def take(quantity):
            target = arrows(snapshot())[quantity]
            self.assertIn("You pick up", wizard.command(f"take #{target}"))
            return snapshot()

        self.assertEqual(set(arrows(initial)), {"10", "5", "2"})
        before = take("10")
        boundary = before["history"][-1]["id"]
        first, = before["state"]["observation"]["inventory"]
        self.assertEqual(first["quantity"], "10")
        # 10 is the authored physical ID, independent of the observer's handle.
        self.assertIn("recipe=arrow", wizard.command("wizard item inspect 10"))
        merged = take("5")
        stack, = merged["state"]["observation"]["inventory"]
        self.assertEqual((stack["id"], stack["quantity"]), (first["id"], "15"))
        self.assertIn("15 x arrow", wizard.command("inventory"))
        self.assertIn("origin=mixed", wizard.command("wizard item inspect 10"))
        self.assertNotIn("origin=mixed", str(merged["state"]))
        self.assertNotIn("Server error", wizard.command(f"wizard rewind {boundary}"))
        restored = snapshot()
        self.assertNotEqual(restored["branch"], before["branch"])
        self.assertDisclosedStateEqual(restored["state"], before["state"])
        self.assertIn("recipe=arrow", wizard.command("wizard item inspect 10"))
        self.assertDisclosedStateEqual(take("5")["state"], merged["state"])
        self.assertIn("origin=mixed", wizard.command("wizard item inspect 10"))
        self.flush_save()
        observer.stop()
        wizard.stop()
        server.stop()
        shutil.rmtree(package)
        self.server(wizard=True, scenario="items", seed=None)
        player, _ = self.text(TOKEN)
        self.assertIn("15 x arrow", player.command("inventory"))
        _, resumed = self.client(observe=True)
        self.assertDisclosedStateEqual(resumed["state"], merged["state"])

    def test_scripted_wizard_scenario_rewind_multiple_frontends_and_disabled_resume(self):
        server = self.server(wizard=True)
        wizard, welcome = self.text()
        self.assertIn("WIZARD GAME", welcome)
        capture = self.save.parent / "wizard.ppm"
        spectator, initial = self.spectator(capture)
        text_spectator, welcome = self.text(SPECTATOR_TOKEN)
        self.assertIn("WIZARD GAME", welcome)
        self.assertIn("read-only", welcome)
        self.assertTrue(initial["state"]["wizard_game"])
        fixture = load_fixture("wizard-foundation.json")
        seen = initial
        for step in fixture["steps"]:
            command = step["command"]
            if selector := step.get("target_item"):
                candidates = [ground["item"]["id"]
                              for ground in seen["state"]["observation"]["ground_items"]
                              if ground["item"]["name"] == selector["name"]
                              and ground["position"] == selector["position"]]
                self.assertEqual(len(candidates), 1, f"Ambiguous fixture selector: {selector}")
                command = command.format(target_item=candidates[0])
            previous_revision = int(seen["state"]["revision"])
            output = wizard.command(command)
            self.assertNotIn("Server error", output, command)
            if step["command"] == "wait":
                previous_entries = {entry["id"] for entry in seen["history"]}
                def waited(frame):
                    return any(entry["id"] not in previous_entries
                               and entry["content"].get("event") == {"type": "waited"}
                               and int(entry["tick"]) == step["tick"] - 100
                               for entry in (frame.get("history") or []))
                seen = self.ascii_frame(spectator, waited)
                self.assertTrue(seen["state"]["wizard_game"])
            elif not step["command"].startswith("note"):
                seen = self.ascii_frame(spectator, lambda f: int(f["state"]["revision"]) > previous_revision)
                self.assertEqual(seen["state"]["observation"]["position"], {"x":0,"y":0,"z":0})
                self.assertEqual(seen["state"]["observation"]["tick"], str(step["tick"]))
                self.assertTrue(seen["state"]["wizard_game"])
        old_branch = seen["branch"]
        self.assertNotIn("Private abandoned future", str(seen))
        self.assertFalse(any(e["content"]["type"] == "wizard" for e in seen["history"]))
        self.assertIn("Your surroundings", text_spectator.command("sync"))
        for command in ["wizard rewind initial", "wizard item tablet 1 1 1 0", "note Forbidden"]:
            self.assertIn("read-only", text_spectator.command(command))
        self.assertIn("read-only", self.key(spectator, "control")["status"])
        self.flush_save()
        before = self.save.read_bytes()
        self.assertIn("read-only", self.key(spectator, "pickup")["status"])
        self.assertEqual(self.save.read_bytes(), before)
        self.assertNotIn("Server error", wizard.command("wizard rewind initial"))
        rewound = self.ascii_frame(spectator, lambda f: f["branch"] != old_branch)
        self.assertEqual(rewound["state"]["observation"]["tick"], '0')
        self.assertEqual(rewound["state"]["observation"]["inventory"], [])
        self.assertNotIn("known_places", rewound["state"]["observation"])
        self.assertIn("Private abandoned future", wizard.command(f"branch-history {old_branch}"))
        self.assertNotIn("Private abandoned future", text_spectator.command(f"branch-history {old_branch}"))
        wizard.command("take token")
        alternate = self.ascii_frame(spectator, lambda f: f["state"]["observation"]["tick"] == '50'
            and bool(f["state"]["observation"]["inventory"]))
        self.assertEqual(alternate["state"]["observation"]["tick"], '50')
        target = alternate["history"][-1]["id"]
        wizard.command("wizard actor 75 1 2 1 0")
        # Spawns during play take their region's identities.
        second, _ = self.text(actor=spawned_actor(1))
        wizard.command("wait")
        # A response on actor 1's socket does not mean the spawn has consumed its
        # pushed readiness revision. Establish that boundary before acting.
        self.assertNotIn("Server error", second.command("sync"))
        self.assertNotIn("Server error", second.command("wait"))
        self.assertNotIn("Server error", wizard.command(f"wizard rewind {target}"))
        restored = self.ascii_frame(spectator, lambda f: f["branch"] != alternate["branch"])
        self.assertDisclosedStateEqual(restored["state"], alternate["state"])
        # Removed actors' connections end explicitly at rewind.
        self.assertNotEqual(second.child.wait(timeout=15), 0)
        wizard.command("release")
        player, _ = self.text(TOKEN)
        waited = player.command("wait")
        self.assertIn("Action: Resolved.", waited)
        self.assertIn("Time passes.", waited)
        old_entries = {entry["id"] for entry in restored["history"]}
        delivered = self.ascii_frame(spectator, lambda f: any(
            entry["id"] not in old_entries
            and entry["content"].get("event") == {"type": "waited"}
            and entry["tick"] == "50" for entry in (f.get("history") or [])))
        # Pure Wait delivers its causal outcome, not an unsolicited picture.
        # A separate real attachment captures the final payload for restart equality.
        fresh, final = self.spectator()
        self.assertEqual(final["history"], delivered["history"])
        self.assertEqual(final["state"]["observation"]["tick"], "150")
        fresh.stop()
        player.stop()
        wizard.stop()
        text_spectator.stop()
        self.ascii_save_and_close(spectator, wait_for_simulation=False)
        spectator.child.wait(timeout=10)
        self.assertTrue(capture.exists())
        server.stop()
        server = self.server(wizard=False)
        player, welcome = self.text(TOKEN)
        self.assertIn("WIZARD GAME", welcome)
        self.assertIn("Wizard authority", player.command("wizard rewind initial"))
        resumed, current = self.spectator()
        self.assertDisclosedStateEqual(current["state"], final["state"])
        self.assertEqual(current["branch"], final["branch"])
        self.assertEqual(current["history"], final["history"])

    @non_graphical
    def test_invalid_configuration_never_creates_or_marks_save(self):
        executable = self.bin / ("tor-server" + self.suffix)
        base_env = {k: v for k, v in os.environ.items() if k not in ("TOR_WIZARD_TOKEN", "TOR_SPECTATOR_TOKEN")}
        for flags, extra in [(["--wizard"], {}), (["--wizard"], {"TOR_WIZARD_TOKEN": TOKEN}), ([], {"TOR_WIZARD_TOKEN": WIZARD_TOKEN})]:
            result = subprocess.run([str(executable), "--listen", "127.0.0.1:0", "--save", str(self.save), *flags], env={**base_env, "TOR_SERVER_TOKEN": TOKEN, **extra}, capture_output=True, text=True, timeout=15)
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse(self.save.exists())
            self.assertNotIn(TOKEN, result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
