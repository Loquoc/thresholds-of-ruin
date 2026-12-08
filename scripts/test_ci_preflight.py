"""The lint preflight runs the verifier's exact fmt and clippy steps, nothing else."""
import subprocess
import unittest
from unittest.mock import patch

import ci_preflight
import verify


class PreflightTests(unittest.TestCase):
    def test_commands_are_the_full_debug_rust_partition_lint_steps(self):
        commands = ci_preflight.commands()
        self.assertEqual(list(commands), ['fmt', 'clippy'])
        # Independent expected values, not derived from the code under test.
        self.assertEqual(commands['fmt'], (['cargo', 'fmt', '--all', '--check'], {}))
        self.assertEqual(commands['clippy'], (
            ['cargo', 'clippy', '--workspace', '--all-targets', '--locked',
             '--features', 'tor-server/service-contract-host', '--', '-D', 'warnings'], {}))
        partition = {name: (command, env) for name, command, env in
                     verify.plan('full', set(), [], ci_profile='debug', ci_partition='rust')}
        for name, value in commands.items():
            self.assertEqual(partition[name], value, name)

    def test_missing_verifier_stage_fails_instead_of_skipping_a_lint(self):
        steps = [('fmt', ['cargo', 'fmt', '--all', '--check'], {}), ('rust-debug', ['cargo', 'test'], {})]
        with patch.object(ci_preflight.verify, 'plan', return_value=steps):
            with self.assertRaisesRegex(ValueError, 'clippy'):
                ci_preflight.commands()

    def test_each_stage_runs_one_command_and_returns_its_exit_status(self):
        for stage in ('fmt', 'clippy'):
            for code in (0, 1, 101):
                with self.subTest(stage=stage, code=code):
                    calls = []

                    def runner(command, **options):
                        calls.append((command, options))
                        return subprocess.CompletedProcess(command, code)

                    with patch('sys.stdout'):
                        self.assertEqual(ci_preflight.run(stage, runner=runner), code)
                    self.assertEqual(len(calls), 1)
                    command, options = calls[0]
                    self.assertEqual(command, ci_preflight.commands()[stage][0])
                    self.assertEqual(options['cwd'], ci_preflight.ROOT)
                    self.assertFalse(options['check'])

    def test_unknown_stage_is_rejected_before_running_anything(self):
        def runner(*args, **kwargs):
            raise AssertionError('must not run')

        for stage in ('rustdoc', 'rust-debug', '', 'FMT'):
            with self.subTest(stage=stage), self.assertRaises(ValueError):
                ci_preflight.run(stage, runner=runner)
        with patch('sys.stderr'), self.assertRaises(SystemExit):
            ci_preflight.main(['rustdoc'])


if __name__ == '__main__':
    unittest.main()
