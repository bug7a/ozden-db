#!/usr/bin/env python3
# Bismillah
#
# make-notices.py - Ozden DB
# THIRD-PARTY-NOTICES.txt: the open source parts that go into the app (the Rust crates it links, on every system, read
# from `cargo metadata`; the font and the library of the page) and the texts of their licenses, each text once with
# the parts that use it. MIT, BSD and Apache ask for these notices in every copy of the program, so the file goes with
# the packages (a resource of each in tauri.conf.json; tools/make-msix.ps1 puts it in the MSIX). Run it again when Cargo.lock changes.
#
#     python3 tools/make-notices.py
#
# Started Date: December 2026
# Webpage: https://bug7a.github.io/
#
# Copyright 2026 Bugra Ozden <bugra.ozden@gmail.com> (https://bug7a.github.io/)
# Licensed under the Apache License, Version 2.0
# SPDX-License-Identifier: Apache-2.0

import json
import os
import re
import subprocess
import sys

PROJECT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(PROJECT, "THIRD-PARTY-NOTICES.txt")
APPS = ("ozden-db",)
LICENSE_FILE = re.compile(r"^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE|COPYRIGHT)([-_.].*)?$", re.IGNORECASE)

# The parts of the page: not crates, written here by hand (a name, what it is, its license, the file of its text)
# WHY the text of each too: the font's file holds the copyright of Google, which every copy must keep
PAGE_PARTS = [
    ("basic.js and OzdenUI", "the library and the components of the window", "Apache-2.0", "LICENSE"),
    ("Open Sans 1.10", "the font of the window", "Apache-2.0", "ui/basic/font/open-sans/LICENSE.txt"),
]


def read_metadata():
    output = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--offline"],
        cwd=PROJECT, check=True, capture_output=True, text=True,
    ).stdout
    return json.loads(output)


def linked_packages(metadata):
    """The crates the app links on any system: its normal dependencies, followed down (not the dev and build ones)."""
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    packages = {package["id"]: package for package in metadata["packages"]}
    members = set(metadata["workspace_members"])
    start = [package_id for package_id, package in packages.items() if package["name"] in APPS]
    seen, waiting = set(), list(start)
    while waiting:
        package_id = waiting.pop()
        if package_id in seen:
            continue
        seen.add(package_id)
        for dependency in nodes[package_id]["deps"]:
            if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                waiting.append(dependency["pkg"])
    found = [packages[package_id] for package_id in seen if package_id not in members]
    return sorted(found, key=lambda package: (package["name"], package["version"]))


def license_texts(package):
    folder = os.path.dirname(package["manifest_path"])
    names = sorted(name for name in os.listdir(folder) if LICENSE_FILE.match(name))
    texts = []
    for name in names:
        path = os.path.join(folder, name)
        if os.path.isfile(path):
            with open(path, encoding="utf-8", errors="replace") as file:
                texts.append(file.read().strip())
    return texts


def add_text(users_of_text, text, user):
    # WHY by the words: the same license is often written with other line breaks or spaces
    key = re.sub(r"\s+", " ", text)
    users_of_text.setdefault(key, {"text": text, "users": []})["users"].append(user)


def main():
    packages = linked_packages(read_metadata())
    users_of_text = {}
    without_file = []
    lines = []
    for name, _, _, text_file in PAGE_PARTS:
        with open(os.path.join(PROJECT, text_file), encoding="utf-8") as file:
            add_text(users_of_text, file.read().strip(), name)
    for package in packages:
        label = package["name"] + " " + package["version"]
        source = package.get("repository") or "https://crates.io/crates/" + package["name"]
        lines.append("- " + label + ": " + (package.get("license") or "see its license file") + ", " + source)
        texts = license_texts(package)
        if not texts:
            without_file.append(label)
        for text in texts:
            add_text(users_of_text, text, label)

    with open(OUT, "w", encoding="utf-8") as out:
        out.write("THIRD-PARTY NOTICES OF OZDEN DB\n\n")
        # WHY one line a paragraph: the window of the licenses (About) wraps it at its own width
        out.write("Ozden DB is free and open source (Apache License 2.0: LICENSE). It is made with the open source parts below; "
                  "each keeps its own license. This file is made by tools/make-notices.py from Cargo.lock.\n\n")
        out.write("THE PARTS OF THE WINDOW\n\n")
        for name, what, license_id, _ in PAGE_PARTS:
            out.write("- " + name + " (" + what + "): " + license_id + "\n")
        out.write("\nTHE RUST CRATES (" + str(len(packages)) + "; SQLite itself, bundled by libsqlite3-sys, is in the public domain)\n\n")
        out.write("\n".join(lines) + "\n")
        if without_file:
            out.write("\nThese crates have no license file of their own: their license is the standard text of the license named "
                      "above (the MIT and Apache-2.0 texts below):\n" + ", ".join(without_file) + "\n")
        out.write("\nTHE TEXTS OF THE LICENSES\n")
        ordered = sorted(users_of_text.values(), key=lambda entry: -len(entry["users"]))
        for number, entry in enumerate(ordered, 1):
            out.write("\n" + "=" * 100 + "\n")
            out.write("Text " + str(number) + ", of: " + ", ".join(entry["users"]) + "\n")
            out.write("=" * 100 + "\n\n" + entry["text"] + "\n")

    print(OUT + ": " + str(len(packages)) + " crates, " + str(len(users_of_text)) + " texts of licenses, "
          + str(len(without_file)) + " without a file, " + str(os.path.getsize(OUT) // 1024) + " KB")


if __name__ == "__main__":
    sys.exit(main())
