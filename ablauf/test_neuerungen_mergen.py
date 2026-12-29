"""python ablauf/test_neuerungen_mergen.py, GitHub ist nachgestellt"""
import contextlib, io, json

import neuerungen_mergen as m

NEWS = {"filename": "NEUERUNGEN.md", "status": "modified"}
GONE = {"filename": "neuerungen/suche.md", "status": "removed"}
assert m.foreign([NEWS, GONE]) == []
assert m.foreign([{"filename": "NEUERUNGEN.md", "status": "renamed", "previous_filename": "neuerungen/a.md"}]) == []
for bad in [
    {"filename": "src/main.rs", "status": "modified"},
    {"filename": ".github/workflows/ci.yml", "status": "added"},
    {"filename": "src/main.rs", "status": "removed"},
    {"filename": "neuerungen/neu.md", "status": "added"},
    {"filename": "NEUERUNGEN.md", "status": "renamed", "previous_filename": "LICENSE"},
    {"filename": "NEUERUNGEN.md", "status": "removed"},
]:
    assert m.foreign([NEWS, bad]) == [bad["filename"]], bad


def play(files=(NEWS, GONE), branch="neuerungen-v1.2.0", pr=None, merges=(True,), checks=(), private=False, latest="v1.2.0"):
    """Spielt einen Lauf durch: Exit-Code, die Aufrufe, die etwas ändern, und die Ausgabe"""
    calls, merges = [], list(merges)

    def gh(*args):
        if args[:2] == ("pr", "create"):
            calls.append("create")
            return "https://github.com/o/r/pull/7\n"
        if args[:2] == ("pr", "merge"):
            assert args[args.index("--match-head-commit") + 1] == "abc"
            calls.append(f"merge {args[2]}")
            if not (merges.pop(0) if len(merges) > 1 else merges[0]):
                raise m.GhError("not mergeable")
            return ""
        if args[:2] == ("pr", "view"):
            return json.dumps({"statusCheckRollup": list(checks)})
        path = args[-1]
        answers = {
            "installation/repositories": [{"repositories": [
                {"full_name": "o/r", "name": "r", "default_branch": "main", "private": private, "archived": False}]}],
            "repos/o/r/releases/latest": latest and {"tag_name": latest},
            f"repos/o/r/branches/{branch}": {"commit": {"sha": "abc"}},
            "repos/o/r/compare/main...abc": {"files": list(files)},
            "repos/o/r/pulls": [pr] if pr else [],
            "repos/o/r/rules/branches/main": [
                {"type": "deletion"},
                {"type": "required_status_checks", "parameters": {"required_status_checks": [{"context": "ci"}]}}],
        }
        if (answer := answers.get(path.split("?")[0])) is None:
            raise m.GhError("gh: Not Found (HTTP 404)")
        return json.dumps(answer)

    m.gh, m.time.sleep, code, out = gh, lambda _: None, None, io.StringIO()
    with contextlib.redirect_stdout(out):
        try:
            m.main()
        except SystemExit as end:
            code = int(end.code)
    return code, calls, out.getvalue()


ours, theirs = {"number": 5, "body": m.BODY}, {"number": 5, "body": "Vom Ablauf nach dem Release angelegt."}
fail, other = {"name": "ci", "conclusion": "FAILURE"}, {"name": "nebenbei", "conclusion": "FAILURE"}

assert play()[:2] == (0, ["create", "merge 7"])
# wartet auf die Prüfungen, ein roter Lauf ohne Pflicht hält nichts auf
assert play(merges=(False, False, True), checks=[other])[:2] == (0, ["create", "merge 7", "merge 7", "merge 7"])
# nichts zu tun: kein Release, kein Branch, nur ein alter Branch, schon zusammengeführt, privat
for nothing in [{"latest": None}, {"branch": "x"}, {"branch": "neuerungen-v1.1.0"}, {"files": ()}, {"private": True}]:
    assert play(**nothing)[:2] == (0, []), nothing
# fremde Änderungen im Branch kommen nicht an den Regeln vorbei
code, calls, text = play(files=[NEWS, {"filename": "src/main.rs", "status": "modified"}])
assert (code, calls) == (0, []) and "::warning::o/r: neuerungen-v1.2.0 ändert mehr" in text
# PRs von anderen bleiben, wie sie sind
assert play(pr=theirs)[:2] == (0, [])
assert play(pr=ours)[:2] == (0, ["merge 5"])
# rot: einmal als Fehler, danach nur noch als Warnung und ohne zu warten
code, calls, text = play(merges=(False,), checks=[fail])
assert (code, calls) == (1, ["create", "merge 7"]) and "::error::" in text and "nicht bestanden: ci" in text
code, calls, text = play(merges=(False,), checks=[fail], pr=ours)
assert (code, calls) == (0, ["merge 5"]) and "::warning::" in text
assert play(merges=(False,), pr=ours)[:2] == (0, ["merge 5"])
# irgendwann ist Schluss
code, calls, _ = play(merges=(False,))
assert code == 1 and calls.count("merge 7") == m.ROUNDS
print("ok")
