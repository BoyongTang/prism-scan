"""Exercise both CLI entry points and archive their native executables for release."""
import argparse
import json
from pathlib import Path
import subprocess
import tarfile
import tempfile
import zipfile


def package(target, bin_dir, output):
    windows = target.endswith("-windows-msvc")
    suffix = ".exe" if windows else ""
    binaries = [bin_dir / (name + suffix) for name in ("prism", "prism-cli")]
    with tempfile.TemporaryDirectory() as tmp:
        dataset = Path(tmp) / "smoke.ndjson"
        dataset.write_bytes(b'{"n":1}\n{"n":2}')
        for binary in binaries:
            subprocess.run([binary, "--version"], check=True)
            help_text = subprocess.check_output([binary, "--lang", "fr", "query", "--help"])
            if "--limit" not in help_text.decode("utf-8"):
                raise RuntimeError(f"{binary.name} query help is missing --limit")
            result = subprocess.check_output([
                binary, "--lang", "zh-Hant", "query", ".n == 2 | count", dataset
            ])
            if result.strip() != b"1":
                raise RuntimeError(f"{binary.name} returned an unexpected count: {result!r}")
            report = subprocess.check_output([
                binary, "scan", dataset, "--engine", "simd", "--verify-oracle", "--json"
            ])
            if json.loads(report)["oracle_verified"] is not True:
                raise RuntimeError(f"{binary.name} failed scalar oracle verification")

    output.mkdir(parents=True, exist_ok=True)
    if windows:
        archive = output / f"prism-{target}.zip"
        with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as dest:
            for binary in binaries:
                dest.write(binary, binary.name)
    else:
        archive = output / f"prism-{target}.tar.gz"
        with tarfile.open(archive, "w:gz") as dest:
            for binary in binaries:
                dest.add(binary, arcname=binary.name)
    print(archive)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target")
    parser.add_argument("--bin-dir", default=Path("target/release"), type=Path)
    parser.add_argument("--output", default=Path("target/dist"), type=Path)
    args = parser.parse_args()
    package(args.target, args.bin_dir.resolve(), args.output)
