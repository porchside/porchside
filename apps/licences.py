#!/usr/bin/env python3
"""Writes down what the apps are made with, and its licences, for a page in them.

    licences.py apple|android <file>
"""

import json
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
TEXTS = re.compile(r"(licen[sc]e|copying|notice|unlicense)", re.IGNORECASE)
# These only have a line about their licence, which is the one in apps/LICENSE.
KOTLIN = {
    "Android Jetpack and Media3": "The Android Open Source Project",
    "Kotlin and its coroutines": "JetBrains s.r.o. and Kotlin contributors",
    "OkHttp and Okio": "Square, Inc.",
    "Java Native Access": "Timothy Wall and contributors",
}


def crates() -> list[dict]:
    """Everything that ends up in the app, which is less than what the tests need."""
    asked = ["cargo", "metadata", "--format-version", "1", "--locked"]
    known = json.loads(subprocess.run(asked, cwd=HERE / "core", check=True, stdout=subprocess.PIPE).stdout)
    packages = {one["id"]: one for one in known["packages"]}
    nodes = {one["id"]: one for one in known["resolve"]["nodes"]}
    root = known["resolve"]["root"]
    found, left = set(), [root]
    while left:
        here = left.pop()
        if here in found:
            continue
        found.add(here)
        left += [
            dep["pkg"]
            for dep in nodes[here]["deps"]
            if any(kind["kind"] is None for kind in dep["dep_kinds"])
        ]
    return sorted((packages[one] for one in found - {root}), key=lambda one: one["name"])


def main() -> None:
    system, out = sys.argv[1], Path(sys.argv[2])
    # Many come with the very same text, which is then only shown once.
    texts: dict[str, list[str]] = {}

    def add(name: str, text: str) -> None:
        names = texts.setdefault(text.replace("\r\n", "\n").replace("\f", "").strip(), [])
        if name not in names:
            names.append(name)

    for crate in crates():
        name = f"{crate['name']} {crate['version']}"
        folder = Path(crate["manifest_path"]).parent
        files = sorted(one for one in folder.iterdir() if one.is_file() and TEXTS.match(one.name))
        for file in files:
            add(name, file.read_text(errors="replace"))
        if not files:
            by = ", ".join(re.sub(r"\s*<[^>]*>", "", one) for one in crate["authors"])
            add(name, f"{crate['license']}\n{by}\n{crate['repository'] or ''}")
    add("Bricolage Grotesque, the letters of the headings", (HERE / "art/heading-licence.txt").read_text())
    if system == "android":
        add("Lucide, the small pictures", (HERE / "art/lucide-licence.txt").read_text())
        for name, by in KOTLIN.items():
            add(name, f"Copyright {by}\nLicensed under the Apache License, Version 2.0, which is below.")
    # Porchside's own apps have the same licence as these.
    add("Porchside's apps, and everything here with the Apache License", (HERE / "LICENSE").read_text())

    out.parent.mkdir(parents=True, exist_ok=True)
    # The apps show one part at a time, because all of it is very long.
    out.write_text("\f".join(f"{', '.join(names)}\n\n{text}" for text, names in texts.items()))
    print(f"{out.name}: {len(texts)} licences")


if __name__ == "__main__":
    main()
