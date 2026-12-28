"""Behavior tests for the workspace dependency boundary check."""

from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib
import unittest

from check_architecture import MIRRORED_SOURCES, mirror_violations, violations


def metadata(packages):
    return {"packages": packages, "workspace_members": [p["id"] for p in packages]}


def package(name, dependencies=()):
    return {"name": name, "id": name, "dependencies": list(dependencies)}


def dependency(name, **options):
    return {"name": name, "path": "/workspace/" + name, **options}


class FixtureBoundaryTests(unittest.TestCase):
    def test_fixture_parsing_does_not_change_simulation_features(self):
        root = Path(__file__).resolve().parents[1]
        for name in ("simulation", "test-support"):
            with self.subTest(crate=name):
                manifest = tomllib.loads(
                    (root / "crates" / name / "Cargo.toml").read_text(encoding="utf-8")
                )
                self.assertNotIn("toml", manifest.get("dependencies", {}))
                self.assertIn("toml", manifest["dev-dependencies"])
                if name == "simulation":
                    self.assertNotIn("test-support", manifest.get("features", {}))
                else:
                    self.assertNotIn("tor-simulation", manifest["dev-dependencies"])
                    self.assertEqual(manifest["dependencies"]["tor-simulation"], {"workspace": True})


class ArchitectureTests(unittest.TestCase):
    def test_sprite_client_can_host_but_cannot_read_server_internals(self):
        for name in ("tor-client-common", "tor-client-3d-model", "tor-protocol", "tor-server",
                     "tor-simulation", "tor-world", "tor-scripting"):
            for kind in (None, "dev", "build"):
                with self.subTest(name=name, kind=kind):
                    graph = metadata([package("tor-client-sprite", [dependency(name, kind=kind)])])
                    allowed = name in ("tor-client-common", "tor-client-3d-model", "tor-protocol")
                    if allowed or (name == "tor-server" and kind is None):
                        self.assertEqual(violations(graph), [])
                    else:
                        self.assertEqual(violations(graph), [f"tor-client-sprite -> {name} is forbidden"])

    def test_independent_3d_workspace_can_use_only_disclosed_client_state(self):
        for client in ("tor-client-3d", "tor-client-3d-model"):
            graph = metadata([package(client, [
                dependency("tor-client-common"), dependency("tor-protocol"),
            ])])
            self.assertEqual(violations(graph), [])

    def test_native_workspace_accepts_its_private_server_host(self):
        root = Path(__file__).resolve().parents[1]
        result = subprocess.run(
            [sys.executable, "scripts/check_architecture.py", "--manifest-path", "crates/client-3d/Cargo.toml"],
            cwd=root, capture_output=True, text=True, check=False,
        )
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_only_the_native_application_may_link_the_host_as_a_normal_dependency(self):
        for client in ("tor-client-3d", "tor-client-3d-model", "tor-client-common", "tor-client-headless",
                       "tor-client-text", "tor-client-ascii", "tor-client-bot"):
            for target in ("tor-world", "tor-simulation", "tor-scripting", "tor-server"):
                for kind in (None, "build", "dev"):
                    with self.subTest(client=client, target=target, kind=kind):
                        graph = metadata([package(client, [dependency(target, kind=kind)])])
                        allowed = (client, target, kind) == ("tor-client-3d", "tor-server", None)
                        self.assertEqual(violations(graph), [] if allowed else [f"{client} -> {target} is forbidden"])

    def test_server_dev_edges_are_explicit_and_never_runtime_edges(self):
        for target in ("tor-client-common", "tor-client-ascii", "tor-test-support"):
            for kind in (None, "build", "dev"):
                graph = metadata([package("tor-server", [dependency(target, kind=kind)]), package(target)])
                self.assertEqual(violations(graph), [] if kind == "dev" else [f"tor-server -> {target} is forbidden"])
        graph = metadata([package("tor-server", [dependency("outside-helper", kind="dev")])])
        self.assertEqual(violations(graph), ["tor-server -> outside-helper is forbidden"])

    def test_clients_can_use_shared_protocol(self):
        graph = metadata([
            package("tor-client-text", [dependency("tor-client-common")]),
            package("tor-client-common", [dependency("tor-protocol")]),
            package("tor-protocol"),
        ])
        self.assertEqual(violations(graph), [])

    def test_backend_cannot_leak_through_client_common(self):
        graph = metadata([
            package("tor-client-ascii", [dependency("tor-client-common")]),
            package("tor-client-common", [dependency("tor-simulation")]),
            package("tor-simulation"),
        ])
        self.assertEqual(violations(graph), ["tor-client-common -> tor-simulation is forbidden"])

    def test_alias_optional_target_and_dev_flags_do_not_hide_an_edge(self):
        for options in [
            {"rename": "innocent_alias"},
            {"optional": True},
            {"target": "cfg(windows)"},
            {"kind": "dev"},
            {"kind": "build"},
        ]:
            with self.subTest(options=options):
                graph = metadata([
                    package("tor-client-text", [dependency("tor-world", **options)]),
                    package("tor-world"),
                ])
                self.assertEqual(violations(graph), ["tor-client-text -> tor-world is forbidden"])

    def test_new_workspace_crate_requires_an_explicit_policy(self):
        self.assertEqual(
            violations(metadata([package("tor-new-helper")])),
            ["tor-new-helper has no dependency policy"],
        )

    def test_headless_client_cannot_import_authoritative_state(self):
        for backend in ("tor-world", "tor-simulation", "tor-server"):
            graph = metadata([
                package("tor-client-headless", [dependency(backend)]),
                package(backend),
            ])
            self.assertEqual(violations(graph), [f"tor-client-headless -> {backend} is forbidden"])

    def test_unreviewed_local_dependency_is_rejected_but_registry_crates_are_not(self):
        graph = metadata([
            package("tor-protocol", [
                dependency("outside-helper"),
                {"name": "serde", "source": "registry+example"},
            ]),
        ])
        self.assertEqual(violations(graph), ["tor-protocol -> outside-helper is forbidden"])


class MirroredSourceTests(unittest.TestCase):
    def write(self, root, path, text):
        target = Path(root) / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")

    def test_repository_mirrors_are_identical(self):
        root = Path(__file__).resolve().parents[1]
        self.assertTrue(MIRRORED_SOURCES)
        self.assertEqual(mirror_violations(root), [])

    def test_identical_copies_pass(self):
        with tempfile.TemporaryDirectory() as root:
            self.write(root, "a/x.rs", "fn x() {}\n")
            self.write(root, "b/x.rs", "fn x() {}\n")
            self.assertEqual(mirror_violations(Path(root), [("a/x.rs", "b/x.rs")]), [])

    def test_a_drifted_copy_is_reported(self):
        with tempfile.TemporaryDirectory() as root:
            self.write(root, "a/x.rs", "fn x() {}\n")
            self.write(root, "b/x.rs", "fn x() { todo!() }\n")
            self.assertEqual(
                mirror_violations(Path(root), [("a/x.rs", "b/x.rs")]),
                ["b/x.rs differs from its mirror a/x.rs"],
            )

    def test_a_missing_copy_is_reported(self):
        with tempfile.TemporaryDirectory() as root:
            self.write(root, "a/x.rs", "fn x() {}\n")
            self.assertEqual(
                mirror_violations(Path(root), [("a/x.rs", "b/x.rs")]),
                ["b/x.rs is missing; it mirrors a/x.rs"],
            )


if __name__ == "__main__":
    unittest.main()
