"""Create signed manifests beside the final Redline ZIPs before publishing."""
import argparse
import hashlib
import json
import re
import subprocess
import tempfile
from pathlib import Path
from zipfile import ZipFile


def openssl(*args):
    return subprocess.check_output(["openssl", *args])


def sign(key, public_key, archive, version):
    if archive.name not in ("Redline-Linux-x64.zip", "Redline-Windows-x64.zip"):
        raise SystemExit(f"Unexpected package name {archive.name}")
    windows = archive.name == "Redline-Windows-x64.zip"
    with ZipFile(archive) as package:
        app = package.read("redline.exe" if windows else "redline")
        if f"redline-update-v1:{version}:{public_key}".encode() not in app:
            raise SystemExit(f"{archive} was not built for this version and signing key")
        fields = dict(package=archive.stem, version=version, app=hashlib.sha256(app).hexdigest())
        if windows:
            fields["encoder"] = hashlib.sha256(package.read("ffmpeg.exe")).hexdigest()
    with archive.open("rb") as file:
        fields["archive"] = hashlib.file_digest(file, "sha256").hexdigest()
    data = json.dumps(fields, separators=(",", ":")).encode()
    with tempfile.TemporaryDirectory() as tmp:
        manifest = Path(tmp) / "manifest"
        manifest.write_bytes(data)
        signature = openssl("pkeyutl", "-sign", "-rawin", "-inkey", key, "-in", manifest)
    archive.with_suffix(".update").write_bytes(signature + data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("key", type=Path)
    parser.add_argument("version", nargs="?")
    parser.add_argument("archives", nargs="*", type=Path)
    args = parser.parse_args()
    der = openssl("pkey", "-in", args.key, "-pubout", "-outform", "DER")
    if len(der) != 44 or der[:-32] != bytes.fromhex("302a300506032b6570032100"):
        parser.error("Use an Ed25519 key")
    public_key = der[-32:].hex()
    if args.version is None:
        print(public_key)
        return
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", args.version) or not args.archives:
        parser.error("Supply a stable version without the v prefix and the final ZIP paths")
    for archive in args.archives:
        sign(args.key, public_key, archive, args.version)


if __name__ == "__main__":
    main()
