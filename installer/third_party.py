"""Writes the licences of the Rust libraries inside beside.exe: third_party.py <output file> < cargo metadata."""
import json
import pathlib
import sys

NAMES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT", "OFL", "UFL")


def texts_of(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    files = {path for place in (folder, folder / "fonts") if place.is_dir() for path in place.iterdir() if path.is_file() and path.name.upper().startswith(NAMES)}
    if package["license_file"]:
        files.add(folder / package["license_file"])
    return [path.read_text(encoding="utf-8", errors="replace").strip() for path in sorted(files)]


def main():
    metadata = json.load(sys.stdin)
    used = {node["id"] for node in metadata["resolve"]["nodes"]}
    names_by_text, without_text = {}, []
    for package in sorted(metadata["packages"], key=lambda package: package["name"]):
        if package["id"] not in used or package["source"] is None:
            continue
        name = f"{package['name']} {package['version']} ({package['license'] or 'see below'})"
        texts = texts_of(package)
        if not texts:
            without_text.append(f"{name}, {package['repository']}, by {', '.join(package['authors']) or 'its authors'}")
        for text in texts:
            names_by_text.setdefault(text, []).append(name)
    line = "\n\n" + "=" * 80 + "\n"
    parts = ["Beside for Windows contains these libraries."]
    parts += ["\n".join(names) + "\n\n" + text for text, names in names_by_text.items()]
    if without_text:
        parts.append("These name their licence without including its text:\n" + "\n".join(without_text))
    pathlib.Path(sys.argv[1]).write_text(line.join(parts) + "\n", encoding="utf-8")
    print(f"{len(names_by_text)} licence texts, {len(without_text)} libraries without one")


main()
