"""python ablauf/test_neuerungen_mergen.py, GitHub ist nachgestellt"""
import contextlib, io, json, os, pathlib, subprocess, sys, tempfile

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


def play(files=(NEWS, GONE), branch="neuerungen-v1.2.0", pr=None, merges=(True,), checks=(), private=False, latest="v1.2.0",
         login=""):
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
        if login and path.startswith("installation"):
            raise m.GhError(login)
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
            m.main("--mergen")
        except SystemExit as end:
            code = int(end.code or 0)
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
assert (code, calls) == (0, [])
assert "::warning::o/r: neuerungen-v1.2.0 ändert mehr" in text
# GitHub nennt höchstens 300 Dateien: Fehlt vielleicht etwas in der Liste, mergt es ein Mensch
many = [{"filename": f"neuerungen/{n}.md", "status": "removed"} for n in range(299)]
assert play(files=many)[:2] == (0, ["create", "merge 7"])
code, calls, text = play(files=[NEWS, *many])
assert (code, calls) == (0, [])
assert "::warning::o/r: neuerungen-v1.2.0 ändert zu viele Dateien" in text
# PRs von anderen bleiben, wie sie sind
assert play(pr=theirs)[:2] == (0, [])
assert play(pr=ours)[:2] == (0, ["merge 5"])
# rot: einmal als Fehler, danach nur noch als Warnung und ohne zu warten
code, calls, text = play(merges=(False,), checks=[fail])
assert (code, calls) == (1, ["create", "merge 7"])
assert "::error::" in text
assert "nicht bestanden: ci" in text
code, calls, text = play(merges=(False,), checks=[fail], pr=ours)
assert (code, calls) == (0, ["merge 5"])
assert "::warning::" in text
assert play(merges=(False,), pr=ours)[:2] == (0, ["merge 5"])
# irgendwann ist Schluss
code, calls, _ = play(merges=(False,))
assert (code, calls.count("merge 7")) == (1, m.ROUNDS)
# falsches Token: eine Meldung statt eines Tracebacks
code, calls, text = play(login="gh: Resource not accessible (HTTP 403)")
assert (code, calls) == (1, [])
assert text.startswith("::error::")
assert "HTTP 403" in text


def call(*args):
    """Startet das Skript wirklich, aber ohne Anmeldung und ohne gh: Es kann nichts erreichen, auch wenn es das versucht"""
    with tempfile.TemporaryDirectory() as empty:
        env = {name: value for name, value in os.environ.items() if name.upper() not in ("GH_TOKEN", "GITHUB_TOKEN", "PATH")}
        env |= {"PATH": empty, "GH_CONFIG_DIR": empty, "PYTHONIOENCODING": "cp1252"}
        done = subprocess.run([sys.executable, pathlib.Path(m.__file__), *args], capture_output=True, env=env, cwd=empty)
        return done.returncode, done.stdout.decode("utf-8"), done.stderr.decode("utf-8")


# nur mit dem Schalter geht es los, sonst steht da, was das Skript macht
for args in [["-h"], ["--help"], ["--mergen", "--help"]]:
    code, out, err = call(*args)
    assert (code, err) == (0, ""), args
    assert "„neuerungen-<Tag>“" in out, args
for args in [[], ["--mergne"], ["--mergen", "platzwart"]]:
    code, out, err = call(*args)
    assert (code, out) == (1, ""), args
    assert "„neuerungen-<Tag>“" in err, args
code, out, err = call("--mergen")
assert (code, err) == (1, "")
assert out.startswith("::error::"), out
print("ok")
