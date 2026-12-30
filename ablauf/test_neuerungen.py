"""python ablauf/test_neuerungen.py"""
import pathlib

from neuerungen import EVERYONE, compose, crates, for_people, libraries, marks, number, points_of, section


def lock(**tags):
    return "".join(f'[[package]]\nname = "{n}"\nsource = "git+https://github.com/DcBexter/{n.replace("_", "-")}?tag={t}#abc"\n\n'
                   for n, t in tags.items()) + 'source = "git+https://github.com/fremd/x?tag=v1.0.0#abc"\n'


def news(version):
    return {"tag_name": f"v{version}", "body": f"## Neu in {version}\r\n\r\n- **A:** de{version}\r\n\r\n## New in {version}\r\n\r\n- en{version}\r\n\r\n## What's Changed\r\n* x"}


old, new = libraries(lock(andere="v0.1.0", rust_bausteine="v0.1.9"), "dcbexter"), libraries(lock(andere="v0.1.0", rust_bausteine="v0.1.11"), "DcBexter")
assert old == {"andere": "v0.1.0", "rust-bausteine": "v0.1.9"}
assert number("v0.1.9") < number("0.1.11")
assert section(None, "Neu in") == section("Text", "Neu in") == ""
# alle übersprungenen Versionen, weder die alte noch eine jüngere
releases = [news("0.1.12"), news("0.1.11"), {"tag_name": "v0.1.11-beta", "body": ""}, news("0.1.10"), news("0.1.9")]
assert compose("2.0.1", [], old, new, lambda name: releases) == (
    "## Neu in 2.0.1\n\n- **A:** de0.1.11\n- **A:** de0.1.10\n\n## New in 2.0.1\n\n- en0.1.11\n- en0.1.10\n\n")
# von der Bibliothek passt nichts: nur der Hinweis auf ihr Update
updated = "## Neu in 2.0.1\n\n- Update der gemeinsamen Bausteine auf Version 0.1.11\n\n## New in 2.0.1\n\n- Update of the shared components to version 0.1.11\n\n"
assert compose("2.0.1", [], old, new, lambda name: []) == updated
# auch wenn die Bibliothek selbst nur den Füllsatz hat
silent = {"tag_name": "v0.1.11", "body": compose("0.1.11", [], {}, {}, None)}
assert compose("2.0.1", [], old, new, lambda name: [silent]) == updated
# gar nichts zu sagen
plain = "## Neu in 2.0.1\n\n- Kleine Verbesserungen im Hintergrund\n\n## New in 2.0.1\n\n- Small improvements behind the scenes\n\n"
technical = {"tag_name": "v0.1.11", "body": "## Neu in 0.1.11\n- Neues Feld `special` in `Program`\n- CI schneller\n## New in 0.1.11\n- Crate split\n"}
assert compose("2.0.1", [], old, new, lambda name: [technical]) == updated
foreign = {"tag_name": "v0.1.11", "body": "## Neu in 0.1.11\n- a <!-- space -->\n## New in 0.1.11\n- b <!-- space -->\n"}
assert compose("2.0.1", [], old, new, lambda name: [foreign], {"egui-look"}) == updated
assert compose("2.0.1", ["## Neu\n- eigen\n## New\n- own\n"], old, new, lambda name: [foreign]).split("\n\n")[1] == (
    "- eigen\n- Update der gemeinsamen Bausteine auf Version 0.1.11")
assert for_people("Text\n- **Updates:** laden\n  in Ruhe\n- egui 0.39\n- Spezielle Ordner") == ["- **Updates:** laden\n  in Ruhe", "- Spezielle Ordner"]
# keine neuere Bibliothek
assert compose("2.0.1", [], old, old, None) == compose("2.0.1", [], new, old, None) == plain
# Texte der PRs zuerst, dann die Bibliothek, Doppeltes einmal, Technisches für sich
own = ["## Neu\n\n- **B:** eigen\n- **A:** de0.1.11\n\n## New\n\n- own\n", "## Für Entwickler\n\n- `x` ist weg\n"]
assert compose("2.1.0", own[:1], {}, {}, None) == "## Neu in 2.1.0\n\n- **B:** eigen\n- **A:** de0.1.11\n\n## New in 2.1.0\n\n- own\n\n"
assert compose("2.1.0", own, old, new, lambda name: releases[1:2]).split("\n\n") == [
    "## Neu in 2.1.0", "- **B:** eigen\n- **A:** de0.1.11", "## New in 2.1.0", "- own\n- en0.1.11", "## Für Entwickler", "- `x` ist weg", ""]
assert compose("2.0.1", own[1:], {}, {}, None).startswith(plain)
# nur Punkte zu den Crates, die das Programm benutzt, und ohne die Angabe dahinter
locked = ''.join(f'[[package]]\nname = "{n}"\nversion = "0.0.0"\nsource = "git+https://github.com/{who}/x?tag=v1.0.0#abc"\n\n'
                 for n, who in (("egui-look", "DcBexter"), ("app-settings", "DcBexter"), ("space", "fremd")))
assert crates(locked, "dcbexter") == crates(locked.replace("\n", "\r\n"), "DcBexter") == {"egui-look", "app-settings"}
marked = {"tag_name": "v0.1.11", "body": "## Neu in 0.1.11\r\n- Duplikate <!-- space space-window -->\r\n- **Farben:** neu\r\n  und <!-- space egui-look -->\r\n"
          "- Setup <!-- alle -->\r\n- Ohne\r\n## New in 0.1.11\r\n- Duplicates <!-- space -->\r\n"}
assert compose("2.0.1", [], old, new, lambda name: [marked], crates(locked, "DcBexter")) == (
    "## Neu in 2.0.1\n\n- **Farben:** neu\n  und\n- Setup\n- Ohne\n\n## New in 2.0.1\n\n- Update of the shared components to version 0.1.11\n\n")
# in den eigenen Texten bleibt die Angabe stehen, die Programme lesen sie aus dem Release
assert "- a <!-- space -->" in compose("2.1.0", ["## Neu\n- a <!-- space -->\n## New\n- b <!-- space -->\n"], {}, {}, None)
# jeder neue Punkt hier sagt, zu welchen Crates er gehört, sonst landet er in Programmen, die damit nichts anfangen können
root = pathlib.Path(__file__).resolve().parent.parent
known = {path.name for path in (root / "crates").iterdir()} | {EVERYONE}
for file in (root / "neuerungen").glob("*.md"):
    for point in (p for heading in ("Neu", "New") for p in points_of(section(file.read_text("utf-8"), heading))):
        assert marks(point) and marks(point) <= known, f"{file.name}: Am Ende fehlt, wen das betrifft, etwa „<!-- space -->“ oder „<!-- alle -->“: {point}"
print("ok")
