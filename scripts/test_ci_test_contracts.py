"""Independent source fixtures for objective-based PR selection; no applications run."""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import ci_test_contracts as contracts


class ContractSelectionTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.ids = list(contracts.SMOKE_LINUX + contracts.SMOKE_WINDOWS + contracts.SMOKE_RELEASE)
        self.ids += [
            'test_example_process.Examples.test_one',
            'test_example_process.Examples.test_new_method',
            'test_tooling.Tools.test_valid',
            'test_ruleset_sources.RulesetSources.test_real_compiler',
            'test_example_process.PureHelpers.test_windows_paths',
            'test_floor_activation_process.OmittedRoomTopologyProcess.test_dark_maze_search_traversal_and_source_free_revisit_keep_real_cells',
            'test_rogue_earned_route_process.RogueEarnedRouteProcesses.test_fixed_seed42_earned_hd_reexecutes_with_exact_source_free_restore_and_gross_flows',
        ]
        self.ids = sorted(set(self.ids))
        # Independent fixture semantics, not inferred from filename or selector.
        self.metadata = {identity: {'process': identity not in {
            'test_tooling.Tools.test_valid', 'test_example_process.PureHelpers.test_windows_paths'},
            'graphical': identity == 'test_paired_stairs_process.PairedStairsAsciiProcess.test_native_generated_pair_round_trip'}
            for identity in self.ids}
        self.repository_owners = contracts.REVIEWED_OWNERS
        owners = {}
        for identity in self.ids:
            module, cls, _ = identity.split('.')
            owners.setdefault(module, set()).add(cls)
            self.source(f'scripts/{module}.py', '')
        self.owner_patch = patch.object(contracts, 'REVIEWED_OWNERS', owners)
        self.owner_patch.start()
        self.addCleanup(self.owner_patch.stop)

    def source(self, name, value=''):
        target = self.root / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(value, encoding='utf-8')

    def select(self, *paths, ids=None):
        selected = self.ids if ids is None else ids
        metadata = {identity: self.metadata.get(identity, {'process': False, 'graphical': False}) for identity in selected}
        return contracts.select(list(paths), selected, root=self.root, test_metadata=metadata)

    def test_birth_inventory_content_owner_covers_discovered_methods(self):
        import test_rogue_birth_inventory_content as birth
        module = 'test_rogue_birth_inventory_content'
        self.assertEqual(self.repository_owners[module], ('RogueBirthInventoryContent',))
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(birth.RogueBirthInventoryContent)
        ids = [test.id() for test in suite]
        self.assertEqual(len(ids), 8)
        self.assertTrue(all(identity.startswith(module + '.RogueBirthInventoryContent.test_') for identity in ids))
        with patch.dict(contracts.REVIEWED_OWNERS, {module: ('RogueBirthInventoryContent',)}):
            self.source('scripts/' + module + '.py')
            result = self.select('scripts/' + module + '.py', ids=sorted(set(self.ids + ids)))
        self.assertFalse(result['full_required'], result['reasons'])
        self.assertTrue(set(ids).issubset(result['linux_debug']))

    def test_changed_known_class_selects_every_current_method_not_old_snapshot(self):
        result = self.select('scripts/test_example_process.py')
        self.assertFalse(result['full_required'], result)
        self.assertIn('test_example_process.Examples.test_new_method', result['linux_debug'])
        self.assertIn('test_example_process.Examples.test_one', result['linux_debug'])

    def test_new_unowned_class_or_module_requires_full(self):
        for unknown in ('test_example_process.NewClass.test_one', 'test_new.NewClass.test_one'):
            with self.subTest(unknown=unknown):
                result = self.select('scripts/test_example_process.py', ids=self.ids + [unknown])
                self.assertTrue(result['full_required'])

    def test_missing_fixed_boundary_and_duplicate_identity_require_full(self):
        self.assertTrue(self.select('scripts/test_example_process.py', ids=self.ids[1:])['full_required'])
        self.assertTrue(self.select('scripts/test_example_process.py', ids=self.ids + self.ids[:1])['full_required'])

    def test_transitive_local_import_in_function_selects_actual_callers(self):
        self.source('scripts/shared.py')
        self.source('scripts/middle.py', 'def use():\n import shared\n')
        self.source('scripts/test_example_process.py', 'from middle import use\n')
        result = self.select('scripts/shared.py')
        self.assertFalse(result['full_required'], result)
        self.assertIn('test_example_process.Examples.test_new_method', result['linux_debug'])

    def test_runtime_script_consumer_is_selected_even_with_existing_pure_import_owner(self):
        self.source('scripts/arena_starter_study.py')
        self.source('scripts/test_tooling.py', 'import arena_starter_study\n')
        # Hand-authored fixture exercises a reviewed runtime edge, not an import.
        self.source('scripts/test_arena_starter_study_process.py', '')
        identity = 'test_arena_starter_study_process.StarterStudyProcesses.test_real_cli'
        with patch.dict(contracts.REVIEWED_OWNERS, {'test_arena_starter_study_process': ('StarterStudyProcesses',)}):
            self.metadata[identity] = {'process': True, 'graphical': False}
            result = self.select('scripts/arena_starter_study.py', ids=self.ids + [identity])
        self.assertFalse(result['full_required'], result)
        self.assertIn(identity, result['linux_debug'])
        self.assertIn(identity, result['windows_debug'])
        self.assertTrue(result['requires_apps'])

    def test_new_local_script_launch_does_not_hide_behind_existing_pure_import(self):
        self.source('scripts/new_runtime.py')
        self.source('scripts/test_tooling.py', 'import new_runtime\n')
        self.source('scripts/test_example_process.py',
                    "import subprocess, sys\ndef launch():\n subprocess.run([sys.executable, 'new_runtime.py'])\n")
        result = self.select('scripts/new_runtime.py')
        self.assertTrue(result['full_required'])
        self.assertIn('cannot resolve Python source dependencies', result['reasons'])

    def script(self, module, source=''):
        self.source(f'scripts/{module}.py', source)

    def test_copied_bot_modules_and_cli_launches_select_their_consumers(self):
        for name in ('rogue_player', 'rogue_gear', 'rogue_o_matic'):
            self.script(name)
        self.script('rogue_o_matic_cohort',
                    'files = ("rogue_player.py", "rogue_gear.py", "rogue_o_matic.py")')
        self.script('test_rogue_o_matic_cohort', 'import rogue_o_matic_cohort')
        self.script('test_rogue_bot_process', 'command = "rogue_o_matic.py"')
        process = 'test_rogue_bot_process.RogueBotProcess.test_cli'
        cohort = 'test_rogue_o_matic_cohort.CohortSummaryTests.test_snapshot'
        with patch.dict(contracts.REVIEWED_OWNERS, self.repository_owners):
            self.metadata[process] = {'process': True, 'graphical': False}
            for name, witness in [('rogue_gear', cohort), ('rogue_player', cohort), ('rogue_o_matic', process)]:
                result = self.select(f'scripts/{name}.py', ids=self.ids + [cohort, process])
                self.assertFalse(result['full_required'], result['reasons'])
                for lane in ('linux_debug', 'windows_debug'):
                    self.assertIn(witness, result[lane])

    def test_sdk_sources_select_public_api_and_live_bot_consumers(self):
        self.script('test_rogue_bot_process', 'package = "tor_client_bot"')
        self.script('test_tooling', 'from tor_client_bot.game import Turn')
        process = 'test_rogue_bot_process.RogueBotProcess.test_cli'
        sdk = 'crates/client-bot/python/tor_client_bot/'
        with patch.dict(contracts.REVIEWED_OWNERS, self.repository_owners):
            self.metadata[process] = {'process': True, 'graphical': False}
            for module in ('__init__', 'game', 'models', 'navigation', 'training', 'unknown'):
                path = sdk + module + '.py'
                self.source(path)
                result = self.select(path, ids=self.ids + [process])
                if module == 'unknown':
                    self.assertTrue(result['full_required'])
                    continue
                self.assertFalse(result['full_required'], result['reasons'])
                self.assertTrue(result['requires_apps'])
                self.assertFalse(result['requires_rust'])
                for lane in ('linux_debug', 'windows_debug'):
                    self.assertIn(process, result[lane])
                    self.assertIn('test_tooling.Tools.test_valid', result[lane])

    def test_actual_reviewed_runtime_cli_edges_are_registered(self):
        self.assertIn('test_rogue_playable_study_process', contracts.RUNTIME_SCRIPT_EDGES['rogue_roster_study'])
        self.assertIn('test_arena_starter_study_process', contracts.RUNTIME_SCRIPT_EDGES['arena_starter_study'])
        for name in ('client', 'combat', 'item', 'physics', 'place', 'strike'):
            self.assertIn('perf_compare', contracts.RUNTIME_SCRIPT_EDGES[name + '_performance_report'])

    def test_unknown_data_deleted_helper_and_unowned_source_fail_closed(self):
        self.source('scripts/fixtures/new-data.bin')
        self.source('other/new.rs')
        for name in ('scripts/fixtures/new-data.bin', 'scripts/deleted.py', 'other/new.rs'):
            with self.subTest(path=name):
                self.assertTrue(self.select(name)['full_required'])

    def test_protocol_compatibility_does_not_claim_full_long_route_coverage(self):
        self.source('crates/protocol/src/projectile_choices.rs')
        result = self.select('crates/protocol/src/projectile_choices.rs')
        self.assertFalse(result['full_required'], result)
        self.assertTrue(result['consumer_3d'])
        self.assertNotIn('test_rogue_earned_route_process.RogueEarnedRouteProcesses.test_fixed_seed42_earned_hd_reexecutes_with_exact_source_free_restore_and_gross_flows', result['linux_debug'])
        self.assertIn('full-cadence', result['contracts'])

    def test_generation_and_growth_escalate_their_unique_routes(self):
        examples = [('crates/server/src/generation_maze.rs', 'test_floor_activation_process.OmittedRoomTopologyProcess.test_dark_maze_search_traversal_and_source_free_revisit_keep_real_cells'),
                    ('crates/simulation/src/earned_growth.rs', 'test_rogue_earned_route_process.RogueEarnedRouteProcesses.test_fixed_seed42_earned_hd_reexecutes_with_exact_source_free_restore_and_gross_flows')]
        for path, expected in examples:
            self.source(path)
            result = self.select(path)
            self.assertFalse(result['full_required'], result)
            self.assertIn(expected, result['linux_debug'])

    def test_shared_simulation_world_runtime_owns_both_routes_and_arena(self):
        for path in ('crates/simulation/src/player_advancement.rs', 'crates/simulation/src/locomotion.rs',
                     'crates/simulation/src/navigation_map.rs', 'crates/simulation/src/arena.rs',
                     'crates/world/src/lib.rs'):
            self.source(path)
            result = self.select(path)
            self.assertIn('floor-route', result['contracts'], path)
            self.assertIn('earned-route', result['contracts'], path)
            if path.startswith('crates/simulation/'):
                self.assertIn('arena', result['contracts'], path)

    def test_unreviewed_protocol_module_fails_full_instead_of_guessing_representation(self):
        self.source('crates/protocol/src/new_shape.rs')
        self.assertTrue(self.select('crates/protocol/src/new_shape.rs')['full_required'])

    def test_reviewed_protocol_modules_select_route_wire_coverage(self):
        earned = 'test_rogue_earned_route_process.RogueEarnedRouteProcesses.test_fixed_seed42_earned_hd_reexecutes_with_exact_source_free_restore_and_gross_flows'
        release = 'test_checkpoint_process.CheckpointProcesses.test_checkpoint_tail_crash_and_restart_through_real_headless_client'
        for name in ('atmosphere.rs', 'attachments.rs', 'chart_pages.rs', 'chart_pages/read.rs', 'chart_pages/stream.rs',
                     'chart_pages/tests.rs', 'effect_presentation.rs', 'item_identity.rs', 'item_knowledge.rs',
                     'item_transfer.rs', 'object_presentation.rs', 'outcome_facts.rs', 'perceived.rs', 'planes.rs',
                     'user_message.rs', 'wizard_report.rs'):
            path = 'crates/protocol/src/' + name
            with self.subTest(path=path):
                self.source(path)
                result = self.select(path)
                self.assertFalse(result['full_required'], result['reasons'])
                self.assertTrue(result['requires_rust'] and result['requires_apps'] and result['consumer_3d'])
                for contract in ('protocol', 'persistence', 'floor-route', 'earned-route'):
                    self.assertIn(contract, result['contracts'])
                self.assertIn(earned, result['linux_debug'])
                self.assertIn('test_example_process.Examples.test_one', result['windows_debug'])
                self.assertIn(release, result['linux_release'])
        # Unreviewed modules still fail closed, including one sharing a route-wire prefix.
        for path in ('crates/protocol/src/chart_pagesx.rs', 'crates/protocol/src/chart_pages/new.rs',
                     'crates/protocol/src/planes_v2.rs'):
            with self.subTest(path=path):
                self.source(path)
                self.assertTrue(self.select(path)['full_required'])

    def test_scripting_runtime_selects_rust_applications_and_both_routes(self):
        for path in ('crates/scripting/src/dress.rs', 'crates/scripting/src/lib.rs', 'crates/scripting/src/context.rs'):
            with self.subTest(path=path):
                self.source(path)
                result = self.select(path)
                self.assertFalse(result['full_required'], result['reasons'])
                self.assertTrue(result['requires_rust'] and result['requires_apps'])
                self.assertIn('floor-route', result['contracts'])
                self.assertIn('earned-route', result['contracts'])
                self.assertIn('test_floor_activation_process.OmittedRoomTopologyProcess.test_dark_maze_search_traversal_and_source_free_revisit_keep_real_cells',
                              result['linux_debug'])
                self.assertIn('test_example_process.Examples.test_one', result['windows_debug'])
        self.source('crates/scripting/Cargo.toml')
        self.assertTrue(self.select('crates/scripting/Cargo.toml')['full_required'])

    def test_tla_models_need_only_the_tooling_baseline(self):
        paths = ['specs/tla/preparation-validity/PreparationValidity.tla', 'specs/tla/preparation-validity/README.md',
                 'specs/tla/preparation-validity/PreparationValidity.cfg', 'specs/tla/preparation-validity/check.py']
        for path in paths:
            self.source(path)
        result = self.select(*paths)
        self.assertFalse(result['full_required'], result['reasons'])
        self.assertFalse(result['requires_rust'] or result['requires_apps'] or result['consumer_3d'])
        self.assertIn('test_tooling.Tools.test_valid', result['linux_debug'])
        self.assertIn('test_tooling.Tools.test_valid', result['windows_debug'])
        # Other top-level specification data is still unmapped.
        self.source('specs/other/model.tla')
        self.assertTrue(self.select('specs/other/model.tla')['full_required'])

    def test_process_harness_selects_every_process_test_on_both_debug_lanes_and_release(self):
        self.source('scripts/process_harness.py')
        self.source('scripts/test_example_process.py', 'import process_harness\n')
        self.source('scripts/segmented_process_capture.py')
        process = sorted(identity for identity, row in self.metadata.items() if row['process'])
        result = self.select('scripts/process_harness.py')
        self.assertFalse(result['full_required'], result['reasons'])
        self.assertTrue(result['requires_apps'])
        for lane in ('linux_debug', 'windows_debug', 'linux_release'):
            self.assertTrue(set(process) <= set(result[lane]), lane)
        for domain in ('floor-route', 'earned-route', 'arena', 'transport', 'performance'):
            self.assertIn(domain, result['contracts'])
        # Sibling capture machinery keeps its existing release smoke selection.
        self.source('scripts/test_example_process.py', 'import segmented_process_capture\n')
        sibling = self.select('scripts/segmented_process_capture.py')
        self.assertFalse(sibling['full_required'], sibling['reasons'])
        self.assertEqual(sibling['linux_release'], list(contracts.SMOKE_RELEASE))

    def test_reviewed_path_reference_widens_selection_and_unreviewed_one_fails_closed(self):
        self.source('scripts/shared_data.py')
        self.source('scripts/test_tooling.py', 'import shared_data\n')
        self.source('scripts/test_example_process.py', "SOURCE = 'scripts/shared_data.py'\n")
        unreviewed = self.select('scripts/shared_data.py')
        self.assertTrue(unreviewed['full_required'])
        self.assertIn('cannot resolve Python source dependencies', unreviewed['reasons'])
        with patch.dict(contracts.PATH_REFERENCE_EDGES, {'shared_data': ('test_example_process',)}):
            reviewed = self.select('scripts/shared_data.py')
        self.assertFalse(reviewed['full_required'], reviewed['reasons'])
        for lane in ('linux_debug', 'windows_debug'):
            self.assertIn('test_example_process.Examples.test_one', reviewed[lane])
            self.assertIn('test_tooling.Tools.test_valid', reviewed[lane])

    def test_every_repository_script_path_reference_is_reviewed(self):
        # Unreviewed literal references silently cost a full matrix; catch them here.
        root = Path(__file__).resolve().parent.parent
        modules = [path.stem for path in (root / 'scripts').glob('*.py')]
        contracts._callers(root, modules)

    def test_save_representation_selects_both_route_contracts(self):
        self.source('crates/server/src/save_schema.rs')
        result = self.select('crates/server/src/save_schema.rs')
        self.assertIn('floor-route', result['contracts'])
        self.assertIn('earned-route', result['contracts'])

    def test_scenario_only_3d_refresh_does_not_select_full_renderer(self):
        self.source('crates/client-3d/scenarios/menagerie/scenario.toml')
        result = self.select('crates/client-3d/scenarios/menagerie/scenario.toml')
        self.assertFalse(result['full_required'], result)
        self.assertFalse(result['consumer_3d'])
        self.assertIn('scenario', result['contracts'])

    def test_malformed_inventory_or_path_fails_closed(self):
        for ids in ([], ['_FailedTest.import_failure'], ['bad'], ['test_x.X.test_x']):
            self.assertTrue(self.select('scripts/test_example_process.py', ids=ids)['full_required'])
        for path in ('../escape', '/absolute', 'scripts\\test_example_process.py', 'scripts/./test_example_process.py'):
            self.assertTrue(self.select(path)['full_required'])

    def test_pure_tooling_requires_neither_compiler_nor_application_build(self):
        result = self.select('scripts/test_tooling.py')
        self.assertFalse(result['requires_rust'])
        self.assertFalse(result['requires_apps'])
        self.assertEqual(result['linux_release'], [])
        expected = ['test_example_process.PureHelpers.test_windows_paths', 'test_tooling.Tools.test_valid']
        self.assertEqual(result['linux_debug'], expected)
        self.assertEqual(result['windows_debug'], expected)

    def test_process_assertions_need_apps_but_not_rust_suite(self):
        result = self.select('scripts/test_example_process.py')
        self.assertFalse(result['requires_rust'])
        self.assertTrue(result['requires_apps'])

    def test_runtime_semantic_changes_need_rust_and_applications(self):
        self.source('crates/server/src/generation_maze.rs')
        result = self.select('crates/server/src/generation_maze.rs')
        self.assertTrue(result['requires_rust'])
        self.assertTrue(result['requires_apps'])

    def test_service_fixture_change_selects_production_host_not_only_mock_tests(self):
        self.source('scripts/service_fixture.py')
        self.source('scripts/service_contract_tests.py', 'import service_fixture\n')
        self.source('scripts/test_tooling.py', 'import service_fixture\n')
        result = self.select('scripts/service_fixture.py')
        self.assertFalse(result['full_required'], result)
        self.assertTrue(result['requires_rust'])

    def test_windows_pure_baseline_uses_discovery_kind_not_process_filename(self):
        result = self.select('scripts/test_example_process.py')
        self.assertIn('test_tooling.Tools.test_valid', result['windows_debug'])
        self.assertIn('test_example_process.PureHelpers.test_windows_paths', result['windows_debug'])

    def test_real_authoring_compiler_owner_is_not_pure_without_harness_inheritance(self):
        result = self.select('scripts/test_ruleset_sources.py')
        self.assertTrue(result['requires_apps'])
        self.assertIn('test_ruleset_sources.RulesetSources.test_real_compiler', result['windows_debug'])
        metadata = {key: dict(value) for key, value in self.metadata.items()}
        metadata['test_ruleset_sources.RulesetSources.test_real_compiler']['process'] = False
        result = contracts.select(['scripts/test_ruleset_sources.py'], self.ids,
                                  root=self.root, test_metadata=metadata)
        self.assertTrue(result['full_required'])

    def test_native_boundary_cannot_be_relabelled_as_pure(self):
        metadata = {key: dict(value) for key, value in self.metadata.items()}
        metadata[contracts.SMOKE_WINDOWS[0]] = {'process': False, 'graphical': False}
        result = contracts.select(['scripts/test_example_process.py'], self.ids,
                                  root=self.root, test_metadata=metadata)
        self.assertTrue(result['full_required'])

    def test_missing_or_inconsistent_metadata_requires_full(self):
        bad_rows = [None, {}, {key: dict(value) for key, value in self.metadata.items()}]
        bad_rows[-1][self.ids[0]]['process'] = 'false'
        for metadata in bad_rows:
            result = contracts.select(['scripts/test_example_process.py'], self.ids,
                                      root=self.root, test_metadata=metadata)
            self.assertTrue(result['full_required'])

    def test_results_are_sorted_deduplicated_and_do_not_mutate_caller(self):
        self.source('crates/protocol/src/projectile_choices.rs')
        before = list(self.ids)
        result = self.select('crates/protocol/src/projectile_choices.rs', 'scripts/test_example_process.py')
        self.assertEqual(self.ids, before)
        for key in ('linux_debug', 'windows_debug', 'linux_release', 'contracts', 'reasons'):
            self.assertEqual(result[key], sorted(set(result[key])))


if __name__ == '__main__':
    unittest.main()
