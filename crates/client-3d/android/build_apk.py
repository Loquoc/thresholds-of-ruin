"""Build the Android APK with the tested Vulkan pool recovery for Mali devices."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tomllib

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
TARGET = "aarch64-linux-android"
VERSION = "30.0.2"
PACKAGE = f"wgpu-hal-{VERSION}"


def extract(archive, digest, directory):
    if hashlib.sha256(archive.read_bytes()).hexdigest() != digest:
        raise ValueError(f"Cargo.lock checksum mismatch for {archive}")
    with tarfile.open(archive) as crate:
        crate.extractall(directory, filter="data")


def prepare(directory, separate):
    """Keep Cargo's shared registry and the desktop dependency graph pristine."""
    with (HERE / "Cargo.lock").open("rb") as lock:
        packages = tomllib.load(lock)["package"]
    hal, = [p for p in packages if p["name"] == "wgpu-hal"]
    if hal["version"] != VERSION:
        raise ValueError("Recheck the Mali workaround before changing wgpu-hal")
    cache = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/cache"
    archive = next(cache.glob(f"index.crates.io-*/{PACKAGE}.crate"), None)
    if archive is None:
        subprocess.run(["cargo", "fetch", "--locked", "--target", TARGET], cwd=HERE, check=True)
        archive = next(cache.glob(f"index.crates.io-*/{PACKAGE}.crate"))
    directory.mkdir(parents=True, exist_ok=True)
    extract(archive, hal["checksum"], directory)
    source = directory / PACKAGE / "src/vulkan/descriptor.rs"
    source.write_text(source.read_text(encoding="utf-8"), encoding="utf-8", newline="\n")
    relative = (directory / PACKAGE).relative_to(ROOT).as_posix()
    subprocess.run(["git", "apply", "--no-index", f"--directory={relative}",
                    HERE / "mali-descriptors.patch"], cwd=ROOT, check=True)
    config = directory / ".cargo/config.toml"
    config.parent.mkdir(exist_ok=True)
    config.write_text(f'paths = ["{PACKAGE}"]\n', encoding="utf-8")

    # cargo-apk runs Cargo from the package directory. Give the isolated
    # package the original library and lockfile and a local paths override.
    manifest = (HERE / "Cargo.toml").read_text(encoding="utf-8")
    client = Path(os.path.relpath(HERE.parent, directory)).as_posix()
    manifest = manifest.replace('path = ".."', f'path = "{client}"')
    manifest = manifest.replace("[lib]", f'[lib]\npath = "{client}/android/src/lib.rs"')
    if separate:
        manifest = manifest.replace('package = "org.example.torprobe"',
                                    'package = "org.example.torprobe.perftest"')
        manifest = manifest.replace("Thresholds of Ruin (experimental)", "Thresholds of Ruin (test)")
    expected = "org.example.torprobe" + (".perftest" if separate else "")
    if tomllib.loads(manifest)["package"]["metadata"]["android"]["package"] != expected:
        raise ValueError("Unexpected Android package ID")
    (directory / "Cargo.toml").write_text(manifest, encoding="utf-8")
    shutil.copyfile(HERE / "Cargo.lock", directory / "Cargo.lock")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--test-app", action="store_true", help="Use a separate app ID and saves")
    options = parser.parse_args()
    directory = ROOT / ".local" / ("kindle-app" if options.test_app else "android-app")
    prepare(directory, options.test_app)
    os.environ.setdefault("CARGO_TARGET_DIR", str(HERE / "target"))
    subprocess.run(["cargo", "apk", "build"], cwd=directory, check=True)


if __name__ == "__main__":
    main()
