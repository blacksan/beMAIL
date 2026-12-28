#!/usr/bin/env python3
"""Writes the licence notices of every Rust crate built into the Android library.

Usage: gen_licences.py OUTPUT_FILE   (run from the repository root)
"""
import collections
import json
import pathlib
import subprocess
import sys

TARGET = "aarch64-linux-android"


def run(*args):
    return subprocess.run(args, check=True, capture_output=True, text=True).stdout


def linked():
    """(name, version) of the crates that end up in the library: no build or dev dependencies."""
    out = run("cargo", "tree", "--locked", "-p", "bemail-mobile", "--target", TARGET, "-e", "normal",
              "--prefix", "none", "--format", "{p}")
    crates = set()
    for line in out.splitlines():
        parts = line.split()
        if len(parts) >= 2 and parts[1].startswith("v"):
            crates.add((parts[0], parts[1][1:]))
    return crates


def main():
    output = pathlib.Path(sys.argv[1])
    wanted = linked()
    packages = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))["packages"]
    listed = []
    texts = collections.OrderedDict()
    for package in sorted(packages, key=lambda p: (p["name"], p["version"])):
        key = (package["name"], package["version"])
        if key not in wanted or package["name"].startswith("bemail"):
            continue
        name = " ".join(key)
        listed.append(f"{name}: {package.get('license') or 'see its licence file'}")
        folder = pathlib.Path(package["manifest_path"]).parent
        for file in sorted(folder.iterdir()):
            upper = file.name.upper()
            if file.is_file() and upper.startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")):
                text = file.read_text(encoding="utf-8", errors="replace").strip()
                texts.setdefault(text, []).append(name)
    if not listed:
        sys.exit("no crates found")
    body = ["\n".join(listed)]
    for text, names in texts.items():
        body.append("----\n" + ", ".join(sorted(set(names))) + "\n\n" + text)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text("\n\n".join(body) + "\n", encoding="utf-8")
    print(f"{len(listed)} crates, {len(texts)} licence texts")


if __name__ == "__main__":
    main()
