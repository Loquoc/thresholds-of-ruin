"""Explicit saves and command admission while the real save writer is stalled."""
import time
import unittest

from process_harness import ProcessTestCase


class SaveBackpressure(ProcessTestCase):
    def test_lagging_storage_rejects_new_commands_while_saving_is_overdue(self):
        self.server("--save-target-ms", 100, "--save-max-ms", 200, "--save-idle-ms", 100,
                    "--save-reply-ms", 300, "--checkpoint-interval", 0,
                    writer_barrier=True)
        player, _ = self.client()
        observer, _ = self.client(observe=True)
        self.flush_save()
        with self.held_save_writer() as barrier:
            self.act(player, {"type": "wait"})
            barrier.wait()
            time.sleep(0.25)  # Exceed the configured maximum unsaved age.
            save = self.request(observer, {"type": "save"})
            self.assertTrue((save.get("error") or "").startswith("SaveBehind"), save.get("error"))
            rejected = self.command(player, {"type": "act", "action": {"type": "wait"}})
            self.assertTrue((rejected.get("error") or "").startswith("SaveBehind"), rejected.get("error"))
        self.flush_save()
        self.assertFalse(self.act(player, {"type": "wait"}).get("error"))


if __name__ == "__main__":
    unittest.main()
