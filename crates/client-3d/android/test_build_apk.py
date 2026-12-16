"""Focused checks for the Android-only Vulkan workaround."""
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

import build_apk


class AndroidPackage(unittest.TestCase):
    def setUp(self):
        root = build_apk.ROOT / ".local"
        root.mkdir(exist_ok=True)
        tmp = tempfile.TemporaryDirectory(dir=root)
        self.addCleanup(tmp.cleanup)
        self.stage = Path(tmp.name)

    def test_rejects_modified_archive_before_extraction(self):
        archive = self.stage / "wrong.crate"
        archive.write_bytes(b"invalid")
        with self.assertRaisesRegex(ValueError, "checksum mismatch"):
            build_apk.extract(archive, "0" * 64, self.stage)

    def test_cargo_uses_local_allocator_and_original_entry_point(self):
        for separate in (False, True):
            build_apk.prepare(self.stage, separate)
            result = subprocess.check_output(
                ["cargo", "metadata", "--offline", "--locked", "--format-version", "1",
                 "--filter-platform", build_apk.TARGET], cwd=self.stage)
            packages = {pkg["name"]: pkg for pkg in json.loads(result)["packages"]}
            hal = Path(packages["wgpu-hal"]["manifest_path"]).resolve()
            self.assertEqual(hal.parent, self.stage.resolve() / build_apk.PACKAGE)
            app = packages["tor-client-3d-android"]
            self.assertEqual(Path(app["targets"][0]["src_path"]).resolve(),
                             build_apk.HERE / "src/lib.rs")
            suffix = ".perftest" if separate else ""
            self.assertEqual(app["metadata"]["android"]["package"], "org.example.torprobe" + suffix)


if __name__ == "__main__":
    unittest.main()
