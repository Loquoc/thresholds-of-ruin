"""Seeded TPE history can be reconstructed without private sampler state."""
import copy
import json
from pathlib import Path
import re
import unittest
from unittest.mock import patch
from arena_search_sampling import initial_state, next_proposal, append_result, verify_state, validate_state, seed_schedule, hash_json, environment, PINNED

SPACE = {"strength": {"type": "integer", "low": 0, "high": 5},
         "style": {"type": "categorical", "choices": ["heavy", "light"]}}


class SearchSamplingTests(unittest.TestCase):
    def test_dependency_allowlist_matches_hash_pinned_requirements(self):
        source = (Path(__file__).resolve().parents[1] / ".github/requirements-arena-search.txt").read_text(encoding="utf-8")
        normalize = lambda name: re.sub(r"[-_.]+", "-", name).lower()
        locked = {normalize(name): version for name, version in
                  re.findall(r"^([A-Za-z0-9_.-]+)==([^\s\\]+)", source, re.MULTILINE)}
        self.assertEqual({normalize(name): version for name, version in PINNED.items()}, locked)

    def test_environment_rejects_old_numpy_before_loading_the_sampler(self):
        old = {**PINNED, "numpy": "2.5.3"}
        with patch("arena_search_sampling.importlib.metadata.version", side_effect=old.__getitem__):
            with self.assertRaisesRegex(ValueError, "pinned environment"):
                environment()

    def test_history_rejects_old_numpy_even_with_valid_integrity_hash(self):
        with patch("arena_search_sampling.importlib.metadata.version", side_effect=PINNED.__getitem__):
            state = initial_state(SPACE, "42")
            state["environment"]["packages"]["numpy"] = "2.5.3"
            state["header_sha256"] = hash_json({key: state[key] for key in
                                               ("format", "seed", "space", "environment")})
            original = copy.deepcopy(state)
            with self.assertRaisesRegex(ValueError, "environment differs from retained history"):
                validate_state(state)
            self.assertEqual(state, original)

    def test_environment_rejects_previous_alembic_before_loading_the_sampler(self):
        old = {**PINNED, "alembic": "1.20.0"}
        with patch("arena_search_sampling.importlib.metadata.version", side_effect=old.__getitem__):
            with self.assertRaisesRegex(ValueError, "pinned environment"):
                environment()

    def test_history_rejects_previous_alembic_even_with_valid_integrity_hash(self):
        with patch("arena_search_sampling.importlib.metadata.version", side_effect=PINNED.__getitem__):
            state = initial_state(SPACE, "42")
            state["environment"]["packages"]["alembic"] = "1.20.0"
            state["header_sha256"] = hash_json({key: state[key] for key in
                                               ("format", "seed", "space", "environment")})
            original = copy.deepcopy(state)
            with self.assertRaisesRegex(ValueError, "environment differs from retained history"):
                validate_state(state)
            self.assertEqual(state, original)

    def test_environment_rejects_old_sqlalchemy_before_loading_the_sampler(self):
        old = {**PINNED, "sqlalchemy": "2.1.4"}
        with patch("arena_search_sampling.importlib.metadata.version", side_effect=old.__getitem__):
            with self.assertRaisesRegex(ValueError, "pinned environment"):
                environment()

    def test_history_rejects_old_sqlalchemy_even_with_valid_integrity_hash(self):
        with patch("arena_search_sampling.importlib.metadata.version", side_effect=PINNED.__getitem__):
            state = initial_state(SPACE, "42")
            state["environment"]["packages"]["sqlalchemy"] = "2.1.4"
            state["header_sha256"] = hash_json({key: state[key] for key in
                                               ("format", "seed", "space", "environment")})
            original = copy.deepcopy(state)
            with self.assertRaisesRegex(ValueError, "environment differs from retained history"):
                validate_state(state)
            self.assertEqual(state, original)

    def test_environment_rejects_previous_sqlalchemy_before_loading_the_sampler(self):
        old = {**PINNED, "sqlalchemy": "2.1.5"}
        with patch("arena_search_sampling.importlib.metadata.version", side_effect=old.__getitem__):
            with self.assertRaisesRegex(ValueError, "pinned environment"):
                environment()

    def test_history_rejects_previous_sqlalchemy_even_with_valid_integrity_hash(self):
        with patch("arena_search_sampling.importlib.metadata.version", side_effect=PINNED.__getitem__):
            state = initial_state(SPACE, "42")
            state["environment"]["packages"]["sqlalchemy"] = "2.1.5"
            state["header_sha256"] = hash_json({key: state[key] for key in
                                               ("format", "seed", "space", "environment")})
            original = copy.deepcopy(state)
            with self.assertRaisesRegex(ValueError, "environment differs from retained history"):
                validate_state(state)
            self.assertEqual(state, original)

    def test_environment_rejects_superseded_sqlalchemy_216_before_loading_the_sampler(self):
        old = {**PINNED, "sqlalchemy": "2.1.6"}
        with patch("arena_search_sampling.importlib.metadata.version", side_effect=old.__getitem__):
            with self.assertRaisesRegex(ValueError, "pinned environment"):
                environment()

    def test_history_rejects_superseded_sqlalchemy_216_even_with_valid_integrity_hash(self):
        with patch("arena_search_sampling.importlib.metadata.version", side_effect=PINNED.__getitem__):
            state = initial_state(SPACE, "42")
            state["environment"]["packages"]["sqlalchemy"] = "2.1.6"
            state["header_sha256"] = hash_json({key: state[key] for key in
                                               ("format", "seed", "space", "environment")})
            original = copy.deepcopy(state)
            with self.assertRaisesRegex(ValueError, "environment differs from retained history"):
                validate_state(state)
            self.assertEqual(state, original)

    def test_previous_patch_versions_are_rejected_individually(self):
        for name, version in (("PyYAML", "6.0.4"), ("tqdm", "4.70.1")):
            with self.subTest(name=name, version=version):
                old = {**PINNED, name: version}
                with patch("arena_search_sampling.importlib.metadata.version", side_effect=old.__getitem__):
                    with self.assertRaisesRegex(ValueError, "pinned environment"):
                        environment()
                with patch("arena_search_sampling.importlib.metadata.version", side_effect=PINNED.__getitem__):
                    state = initial_state(SPACE, "42")
                    state["environment"]["packages"][name] = version
                    state["header_sha256"] = hash_json({key: state[key] for key in
                                                       ("format", "seed", "space", "environment")})
                    original = copy.deepcopy(state)
                    with self.assertRaisesRegex(ValueError, "environment differs from retained history"):
                        validate_state(state)
                    self.assertEqual(state, original)

    def test_json_continuation_after_tpe_startup_and_history_integrity(self):
        state = initial_state(SPACE, "42")
        saved = None
        for ordinal in range(25):
            params = next_proposal(state)
            state = append_result(state, params, -(params["strength"] - 3)**2,
                                  {"coverage": 1 if ordinal == 4 else 0})
            if ordinal == 11:
                saved = json.loads(json.dumps(state))
        for ordinal in range(12, 25):
            self.assertEqual(next_proposal(saved), state["records"][ordinal]["params"])
            saved = append_result(saved, state["records"][ordinal]["params"],
                                  state["records"][ordinal]["value"],
                                  state["records"][ordinal]["constraints"])
        self.assertEqual(saved, state)
        self.assertEqual(verify_state(state), next_proposal(state))
        corrupted = copy.deepcopy(state)
        corrupted["records"][-1]["value"] += 1
        with self.assertRaisesRegex(ValueError, "integrity"):
            verify_state(corrupted)
        rewritten = copy.deepcopy(state)
        rewritten["records"][0]["params"]["strength"] = (rewritten["records"][0]["params"]["strength"] + 1) % 6
        rewritten["records_sha256"] = hash_json(rewritten["records"])
        with self.assertRaisesRegex(ValueError, "next seeded proposal"):
            verify_state(rewritten)
        wrong_environment = copy.deepcopy(state)
        wrong_environment["environment"]["packages"]["optuna"] = "wrong"
        with self.assertRaisesRegex(ValueError, "environment"):
            next_proposal(wrong_environment)

    def test_seed_stages_are_disjoint_stable_and_full_defaults(self):
        values = seed_schedule("42")
        self.assertEqual({key: len(value) for key, value in values.items()},
                         {"training": 20, "screening": 20, "acceptance": 200})
        all_values = sum(values.values(), [])
        self.assertEqual(len(set(all_values)), 240)
        self.assertEqual(seed_schedule("42"), values)
        self.assertNotEqual(seed_schedule("43"), values)
        for value in all_values:
            self.assertEqual(str(int(value)), value)
            self.assertLess(int(value), 2**64)

    def test_invalid_spaces_are_rejected_without_loading_the_sampler(self):
        for space in [{}, {"x": {"type": "integer", "low": 5, "high": 1}},
                      {"x": {"type": "categorical", "choices": [True, 1]}},
                      {"x": {"type": "categorical", "choices": ["same", "same"]}}]:
            with self.subTest(space=space), self.assertRaises(ValueError):
                initial_state(space, "42")
    def test_invalid_results_and_unrequested_parameters_are_rejected(self):
        state = initial_state(SPACE, "42")
        params = next_proposal(state)
        original = copy.deepcopy(state)
        for value in [float("nan"), float("inf"), True]:
            with self.assertRaises(ValueError):
                append_result(state, params, value, {"coverage": 0})
        with self.assertRaises(ValueError):
            append_result(state, {**params, "unexpected": 1}, 0, {"coverage": 0})
        self.assertEqual(state, original)
