"""Writes THIRD_PARTY_NOTICES.md: every library built into Dawsha with its licence text.

Run it from the repository root after changing dependencies, with the folder that holds the phone
page's node_modules: python native/packaging/notices.py native/crates/remote/web/node_modules
"""
import json
import pathlib
import re
import subprocess
import sys

PROGRAMS = ("dawsha-desktop", "dawsha-supervisor", "dawsha-cli")
TARGETS = ("x86_64-pc-windows-msvc", "aarch64-apple-darwin", "x86_64-apple-darwin")
LICENCE_FILE = re.compile(r"^(licen[cs]e|copying|notice|unlicense)", re.I)


def crates():
    """The crates linked into the programs on any system, without build tools, test helpers and Dawsha's own."""
    found = {}
    for target in TARGETS:
        found.update(crates_on(target))
    return sorted(found.values(), key=lambda p: (p["name"], p["version"]))


def crates_on(target):
    command = ["cargo", "metadata", "--format-version", "1", "--filter-platform", target]
    text = subprocess.run(command, cwd="native", capture_output=True, check=True).stdout
    data = json.loads(text)
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    own = set(data["workspace_members"])
    todo = [i for i in own if packages[i]["name"] in PROGRAMS]
    seen = set()
    while todo:
        current = todo.pop()
        if current in seen:
            continue
        seen.add(current)
        for dep in nodes[current]["deps"]:
            if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    macros = {i for i in seen if any("proc-macro" in t["kind"] for t in packages[i]["targets"])}
    return {i: packages[i] for i in seen - own - macros}


def licence_texts(folder, wanted):
    """The licence files in a folder; only the MIT one when the choice is ours and it is there."""
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and LICENCE_FILE.match(f.name)]
    if " OR " in (wanted or "") or "/" in (wanted or ""):
        mit = [f for f in files if "mit" in f.name.lower()]
        files = mit or files
    return [f.read_text(encoding="utf8", errors="replace").replace("\r\n", "\n").strip() for f in files]


def main():
    npm = pathlib.Path(sys.argv[1])
    groups, bare = {}, []

    def add(name, licence, texts):
        for text in texts:
            groups.setdefault(text, []).append(f"{name} ({licence})")
        if not texts:
            bare.append(name)

    for package in crates():
        folder = pathlib.Path(package["manifest_path"]).parent
        name = f"{package['name']} {package['version']}"
        texts = licence_texts(folder, package["license"])
        if texts:
            add(name, package["license"] or "see below", texts)
        else:
            authors = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in package["authors"]) or "its authors"
            bare.append(f"{name}: {package['license']}, copyright {authors}. {package['repository'] or ''}".strip())
    for name in ("xterm", "addon-fit", "addon-unicode11"):
        folder = npm / "@xterm" / name
        version = json.loads((folder / "package.json").read_text(encoding="utf8"))["version"]
        add(f"@xterm/{name} {version}, in the phone page", "MIT", licence_texts(folder, "MIT"))

    out = ["# Third-party notices", "",
           "Dawsha contains the software below, each under its own licence. Made by `native/packaging/notices.py`.", "",
           "## Fonts", "",
           "Geist, JetBrains Mono and IBM Plex Sans Arabic (named \"Dawsha Arabic\" here), under the SIL Open Font License 1.1. "
           "Copyright 2024 The Geist Project Authors, 2020 The JetBrains Mono Project Authors and 2019 IBM Corp.", "",
           "```", pathlib.Path("native/crates/desktop/assets/fonts/OFL-ibm-plex-sans-arabic.txt").read_text(encoding="utf8").strip(), "```", "",
           "## Request feed helper", "",
           "Microsoft.Diagnostics.NETCore.Client and Microsoft.Diagnostics.Tracing.TraceEvent, under the MIT License. "
           "Copyright (c) .NET Foundation and Contributors, and Microsoft Corporation.", "",
           "## Libraries", ""]
    for text, names in sorted(groups.items(), key=lambda item: item[1][0].lower()):
        out += [f"### {names[0]}" if len(names) == 1 else f"### {len(names)} libraries", ""]
        if len(names) > 1:
            out += [", ".join(names), ""]
        fence = "````" if "```" in text else "```"
        out += [fence, text, fence, ""]
    out += ["### Without a licence file of their own", "", *(f"- {line}" for line in bare), ""]
    text = "\n".join(line.rstrip() for line in "\n".join(out).split("\n"))
    pathlib.Path("THIRD_PARTY_NOTICES.md").write_text(text, encoding="utf8", newline="\n")
    print(sum(len(n) for n in groups.values()), "texts used,", len(groups), "different,", len(bare), "without a file")


main()
