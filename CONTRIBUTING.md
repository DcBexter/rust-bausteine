# Entwickeln

Rust kommt über [rustup](https://rustup.rs), die Version steht in `rust-toolchain.toml`.

```
cargo test           # Tests
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo clippy -p rust-bausteine --all-features -- -D warnings
cargo doc --workspace --no-deps   # mit RUSTDOCFLAGS="-D warnings"
```

Wer in `ablauf`, `installer` oder `.github` etwas ändert, startet dazu, was es betrifft. Alles davon macht sonst die CI:

| Prüfung | Wofür | Braucht |
| --- | --- | --- |
| `python ablauf/test_version.py`, `test_neuerungen.py`, `test_neuerungen_mergen.py` | Nummer und Neuerungen | Python, git |
| `pwsh ablauf/test_sonar.ps1` | SonarQube, nur das Lesen der Befunde | PowerShell |
| `sh ablauf/test_apt.sh` | Installieren auf den Runnern | Linux |
| `shellcheck ablauf/*.sh` und `actionlint` | Skripte und Workflows | Docker genügt, die Aufrufe stehen in [`ci.yml`](.github/workflows/ci.yml) |
| `sh ablauf/test_linux.sh` | Linux-Pakete | Linux mit Docker und rpm |
| `pwsh ablauf/test_setup.ps1` | Windows-Setup. Installiert wirklich, also nur auf einem Wegwerf-Rechner | Windows mit Inno Setup 6 |

Unter Linux und Windows laufen dieselben Prüfungen bei jedem PR und Push auf `main`, bei reinen Textänderungen nur im PR (`.github/workflows/ci.yml`).

## Neuer Baustein

1. Crate unter `crates/<name>` anlegen, Version und Lizenz aus dem Workspace (`version.workspace = true`).
2. In `crates/rust-bausteine` als Feature aufnehmen und in der Tabelle der [README](README.md) eintragen.

## Neue Version

Änderungen sammeln sich auf `main`. Ein Release entsteht nur auf Zuruf, dabei vergibt der Ablauf die Nummer und den Tag:

```
gh workflow run release.yml -f veroeffentlichen=true
```

Was für die Nummer und die Neuerungen in den PR gehört, steht in [AGENTS.md](AGENTS.md) und gilt für alle.

Ein Tag gilt für alles in diesem Repo:

- **`feat:`, `fix:` und `perf:`** erhöhen die letzte Zahl. Diese Versionen kommen von selbst in alle Programme.
- **`feat!:` und `fix!:`** erhöhen die mittlere. Programme müssen angepasst werden.

Die Texte unter „Neu“ und „New“ landen in den Neuerungen der Programme, die eine der dahinter genannten Crates benutzen. Nach dem Release nimmt der Ablauf sie in [NEUERUNGEN.md](NEUERUNGEN.md) auf und löscht die einzelnen Dateien.

## Bilder

Banner und Symbol in `packaging` sind mit einer KI erzeugt, der Schriftzug ist danach eingesetzt.
