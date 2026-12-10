"""Builds the Tauri updater manifest (latest.json) from the CI installer artifacts.

usage: updater_manifest.py <artifacts-dir> <release-download-url>
Prints nothing when the build has no signed update packages (signing secret not set).
"""
import datetime
import json
import pathlib
import sys

root, base = pathlib.Path(sys.argv[1]), sys.argv[2].rstrip("/")
version = json.loads(pathlib.Path("package.json").read_text())["version"]
platforms = {}
for sig in root.rglob("*.sig"):
    package = sig.with_suffix("")
    # GitHub stores release assets with spaces replaced by dots
    entry = {"signature": sig.read_text().strip(), "url": f"{base}/{package.name.replace(' ', '.')}"}
    if package.name.endswith(".exe"):
        platforms["windows-x86_64"] = entry
    elif package.name.endswith(".app.tar.gz"):
        platforms["darwin-aarch64" if "aarch64" in package.name else "darwin-x86_64"] = entry
if platforms:
    print(json.dumps({
        "version": version,
        "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": platforms,
    }, indent=2))
