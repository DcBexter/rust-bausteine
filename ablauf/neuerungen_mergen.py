"""Bringt nach einem Release den Branch „neuerungen-<Tag>“ nach main, in allen öffentlichen Repos, in denen die GitHub-App
installiert ist. Das macht neuerungen.yml mit dem Token der App: python3 ablauf/neuerungen_mergen.py --mergen
Ohne --mergen geschieht nichts, denn der Aufruf ändert sofort fremde Repos. Von Hand besser den Ablauf starten:
  gh workflow run neuerungen.yml -R DcBexter/rust-bausteine
Den Branch schiebt rust-aufraeumen.yml aus dem Programm hoch. Hier entsteht daraus der PR, und zwar als App: Bei einem PR von
GITHUB_TOKEN hielte GitHub die Prüfungen an, bis ein Mensch sie freigibt."""
import json, subprocess, sys, time

OURS = "Vom zentralen Ablauf in rust-bausteine angelegt."
BODY = f"{OURS} Er mergt ihn selbst, sobald die Pflichtprüfungen grün sind."
PAUSE, ROUNDS = 20, 105  # zusammen 35 Minuten
MOST_FILES = 300  # mehr nennt GitHub beim Vergleichen nicht, auch nicht auf weiteren Seiten


class GhError(Exception):
    pass


def gh(*args):
    try:
        done = subprocess.run(["gh", *args], capture_output=True, encoding="utf-8")
    except FileNotFoundError:
        raise GhError("gh ist nicht installiert") from None
    if done.returncode:
        raise GhError(f"{done.stderr.strip()} {done.stdout.strip()}".strip())
    return done.stdout


def api(path, default=None):
    """Mit `default` ist es kein Fehler, wenn es das nicht gibt"""
    try:
        return json.loads(gh("api", path))
    except GhError as error:
        if default is None or "HTTP 404" not in str(error):
            raise
        return default


def repos():
    """Private bleiben draußen, das Protokoll kann jeder lesen"""
    pages = json.loads(gh("api", "--paginate", "--slurp", "installation/repositories?per_page=100"))
    return [repo for page in pages for repo in page["repositories"] if not (repo["private"] or repo["archived"])]


def foreign(files):
    """Was nicht zum Zusammenführen gehört. Die App käme an den Regeln für PRs vorbei, deshalb merged sie nur das."""
    def ours(file):
        path, old = file["filename"], file.get("previous_filename")
        text = lambda name: name.startswith("neuerungen/") and name.endswith(".md")
        if path == "NEUERUNGEN.md":
            return file["status"] in ("added", "modified") or file["status"] == "renamed" and text(old)
        return file["status"] == "removed" and text(path)
    return [file["filename"] for file in files if not ours(file)]


def candidate(repo):
    """Der offene PR zur neuesten Version als dict, None: nichts zu tun. Ältere Branches sind liegen geblieben."""
    name, main = repo["full_name"], repo["default_branch"]
    tag = api(f"repos/{name}/releases/latest", {}).get("tag_name")
    if not tag:
        return None
    branch = f"neuerungen-{tag}"
    found = api(f"repos/{name}/branches/{branch}", {})
    if not found:
        return None
    sha = found["commit"]["sha"]
    files = api(f"repos/{name}/compare/{main}...{sha}")["files"]
    if not files:
        return None
    if len(files) >= MOST_FILES:
        raise GhError(f"{branch} ändert zu viele Dateien, um alle zu prüfen. Bitte von Hand mergen")
    if other := foreign(files):
        raise GhError(f"{branch} ändert mehr als die Neuerungen: {', '.join(other[:5])}")
    title = f"chore: Neuerungen von {tag} zusammengeführt"
    job = {"repo": name, "sha": sha, "title": title, "new": False}
    prs = api(f"repos/{name}/pulls?state=open&head={name.split('/')[0]}:{branch}")
    if not prs:
        url = gh("pr", "create", "-R", name, "--base", main, "--head", branch, "--title", title, "--body", BODY).strip()
        return job | {"number": url.rsplit("/", 1)[1], "new": True}
    # Der Ablauf älterer Versionen und Menschen kümmern sich um ihre PRs selbst
    return job | {"number": str(prs[0]["number"])} if (prs[0]["body"] or "").startswith(OURS) else None


def merge(job):
    """None: erledigt, sonst was GitHub sagt. Die Regeln von main gelten auch für die App."""
    try:
        gh("pr", "merge", job["number"], "-R", job["repo"], "--squash", "--delete-branch",
           "--match-head-commit", job["sha"], "--subject", job["title"], "--body", "")
    except GhError as error:
        return str(error)
    return None


def red(job):
    try:
        checks = json.loads(gh("pr", "view", job["number"], "-R", job["repo"], "--json", "statusCheckRollup"))["statusCheckRollup"]
        needed = {name["context"] for rule in api(f"repos/{job['repo']}/rules/branches/{job['main']}")
                  if rule["type"] == "required_status_checks" for name in rule["parameters"]["required_status_checks"]}
    except GhError:
        return []  # beim nächsten Mal wieder
    name = lambda check: check.get("name") or check.get("context")
    result = lambda check: check.get("conclusion") or check.get("state")
    return [name(check) for check in checks if name(check) in needed
            and result(check) in ("FAILURE", "ERROR", "CANCELLED", "TIMED_OUT", "ACTION_REQUIRED")]


def candidates():
    """In jedem Repo der PR, der zu mergen ist"""
    try:
        installed = repos()
    except GhError as error:
        print(f"::error::GitHub gibt die Repos der App nicht heraus, gebraucht wird ihr Token als GH_TOKEN: {' '.join(str(error).split())}")
        sys.exit(1)
    print(f"{len(installed)} öffentliche Repos: {', '.join(repo['name'] for repo in installed)}")
    jobs = []
    for repo in installed:
        try:
            if job := candidate(repo):
                jobs.append(job | {"main": repo["default_branch"]})
        except GhError as error:
            print(f"::warning::{repo['full_name']}: {error}")
    return jobs


def attempt(job, last):
    """Ob der Lauf dadurch rot wird. None, solange der PR noch auf etwas wartet"""
    link = f"https://github.com/{job['repo']}/pull/{job['number']}"
    problem = merge(job)
    if problem is None:
        print(f"Gemergt: {link}")
        return False
    if names := red(job):
        problem = f"nicht bestanden: {', '.join(names)}"
    elif job["new"] and not last:
        return None
    # Eine Mail reicht: Beim nächsten Lauf ist der PR nicht mehr neu
    print(f"::{'error' if job['new'] else 'warning'}::{link} nicht gemergt: {' '.join(problem.split())}")
    return job["new"]


def main(*args):
    if {"-h", "--help"} & set(args):
        print(__doc__)
        return
    if args != ("--mergen",):
        sys.exit(__doc__)
    failed, jobs = False, candidates()
    for round in range(ROUNDS):
        done = [(job, attempt(job, round == ROUNDS - 1)) for job in jobs]
        failed |= any(result for _, result in done)
        jobs = [job for job, result in done if result is None]
        if not jobs:
            break
        time.sleep(PAUSE)
    sys.exit(failed)


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8", line_buffering=True)
    sys.stderr.reconfigure(encoding="utf-8")
    main(*sys.argv[1:])
