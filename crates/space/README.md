# space

Was belegt den Platz? Liest Laufwerke und Ordner ein, sucht darin, findet Duplikate und zeichnet eine Kachelkarte, unter Windows und Linux. Teil von [rust-bausteine](https://github.com/DcBexter/rust-bausteine).

Dieser Baustein liefert nur Daten. Die fertigen Ansichten sind [`space-window`](../space-window/README.md) für egui und [`space-terminal`](../space-terminal/README.md) für ratatui. **Keiner der drei löscht, öffnet oder startet etwas:** Sie sagen dem Programm, was ein Mensch will.

## Einbinden

```toml
rust-bausteine = { git = "https://github.com/DcBexter/rust-bausteine", tag = "vX.Y.Z", features = ["space"] }
```

```rust
use rust_bausteine::space::{scan, search, text};

let found = scan::scan(folder, scan::is_admin(), &Default::default())?;
let query = search::Query::new("*.mp4"); // oder Wörter, die alle im Namen stehen
for id in search::files(&found.tree, &query, None, Default::default(), 20).ids {
    println!("{}  {}", text::bytes(found.tree.node(id).alloc), found.tree.path_of(id).display());
}
```

`scan::start` und `dups::start` tun dasselbe in einem eigenen Thread, mit Fortschritt und Abbruch. `dups::start_in` vergleicht nur, was in einem Ordner liegt.

## Eine eigene Ansicht

`Session` hält alles zusammen, was eine Ansicht braucht: Laufwerke, Baum, Duplikate, Zeichen an Ordnern und das Löschen. Sie wartet nie, `news()` bringt, was andere Threads fertig haben.

1. `read` liest ein, `ask` bereitet die Frage vor dem Löschen vor, `answer(true)` macht daraus `Action::Delete`. Sind Duplikate dabei, sieht zuerst ein eigener Thread nach den Kopien, die bleiben. Dann kommt `Action::Delete` später von `go_ahead`, das die Ansicht nach jedem `news()` fragt, und zwar erst, wenn sie die Aufgabe sofort weitergibt: Holt eine Sekunde lang, gezählt vom Ende der Prüfung an, niemand die Aufgabe ab, wird neu nachgesehen, nach drei Malen bleibt alles liegen. Einlesen, Zurückholen und eine neue Frage schließen eine offene.
2. Das Programm löscht und meldet mit `deleted` je Pfad, was daraus wurde.
3. Danach stimmt der Baum, ohne dass alles neu gelesen wird. Wovon etwas übrig blieb, wird allein neu gelesen.
4. Gibt das Programm mit `session.restore` eine Funktion mit, die Pfade aus dem Papierkorb zurückholt, macht `undo` das letzte Löschen rückgängig. Baum und Duplikate stimmen danach wieder.

## Gut zu wissen

- **Was bleiben muss**, entscheidet das Programm: Es gibt `Session::new` eine Funktion mit, die zu jedem Eintrag den Grund nennt oder zustimmt. Fehlt die Antwort, bleibt der Eintrag. Vor dem Löschen muss das Programm trotzdem noch einmal selbst prüfen, dazwischen kann sich etwas geändert haben.
- **Zeichen an Ordnern:** `set_marks` hängt Text, Größe und eine eigene Kennung an Pfade. Ein Klick darauf kommt als `Action::Mark` zurück. Ordner darüber wissen davon (`marks_below`), damit man nicht jeden Zweig aufklappen muss.
- **Duplikate:** `known` nennt alle Gruppen, die je gefunden wurden, auch aus früheren Suchen in anderen Ordnern. Nach dem Ja zum Löschen sieht die Sitzung nach, ob von jeder Gruppe noch eine Kopie da ist, die bleibt, mit derselben Größe und Zeit wie beim Einlesen. Sonst bleiben auch die anderen, und `News::Deleted` nennt den Grund. Dasselbe gilt für eine Kopie, zu der ein Laufwerk nichts sagt. Gewartet wird, bis zehn Sekunden lang keine Antwort mehr kommt, danach wird nach den übrigen noch einmal gesehen. Solange gilt `is_checking`, und `stop_delete` bricht auch das ab. `Group::which` sucht aus, was markiert wird: alle bis auf die neueste oder die älteste, oder alle in einem Ordner. Eine Datei jeder Gruppe bleibt dabei übrig.
- **Hinspringen:** `go_to` findet einen Ordner oder eine Datei. Ist etwas erst nach dem Einlesen entstanden, wird nur der Ordner neu gelesen, in dem es liegt.
- **Adminrechte:** Der Baustein fragt nie danach. Hat das Programm sie schon, liest er ganze NTFS-Laufwerke auf NVMe und Festplatten direkt aus der Dateitabelle und öffnet auch gesperrte Ordner. Das Recht dafür (Sicherung) gilt nur, solange gelesen wird, und `files::remove` nutzt es auch dann nicht: Was gesperrt ist, bleibt beim Löschen liegen.
- **Adminrechte nur zum Einlesen:** Kann das Programm sie über einen Helfer bekommen, gibt es `session.elevated` eine Funktion mit und setzt `offers.elevate`. Ein Klick auf „nicht lesbar“ kommt als `Action::Elevate`, dann genügt `read_elevated`. Der Helfer liest mit `scan::scan` und schickt den Baum mit `Found::send`, etwa 60 MB für eine Million Einträge. Am anderen Ende macht `Found::receive` daraus wieder einen Baum und weist alles ab, was keiner ist. Sagt der Mensch Nein, bleibt alles, wie es war. Spätere Auffrischungen nutzen den Helfer weiter, aber nur, solange dafür niemand gefragt werden muss. Welchen Pfad er lesen darf, prüft der Helfer selbst.
- **Eine Datei mit mehreren Namen** (Hardlink) belegt ihren Platz einmal, und zwar beim Namen, der am nächsten an der Wurzel liegt, bei Gleichstand beim ersten nach dem Pfad. Die Größen der Ordner sind deshalb bei jedem Einlesen gleich. Wird dieser Name gelöscht, steht der Platz danach beim nächsten. Frei wird er erst mit dem letzten Namen, so sagen es auch die Frage vor dem Löschen (`Question::kept`) und die Meldung danach.
- **Verknüpfungen** werden gezeigt, aber nie betreten, ebenso eingehängte Laufwerke. Unter Linux gehören die Teilbereiche von btrfs zum selben Laufwerk, Schnappschüsse nicht.
- **Dateien in einer Cloud** sind gekennzeichnet (`CLOUD`). Wer sie hier löscht, löscht sie auf allen Geräten, `Question::cloud` zählt sie. Sie werden für den Vergleich nur geöffnet, wenn sie ganz auf dem Rechner liegen.
- **Laufwerke für Datenträger** (CD, DVD) stehen nicht in der Liste, dort lässt sich nichts löschen. Ein Pfad dorthin lässt sich trotzdem einlesen.
- **Speicher:** 56 Byte je Eintrag, dazu sein Name und 4 Byte. Namen dürfen alles enthalten, was das System erlaubt, auch wenn es kein Text ist.
- **Einzeln neu gelesene Ordner:** Hat eine Datei darin noch einen Namen außerhalb, zählt sie an beiden Stellen, bis alles neu eingelesen ist.
- **Sprache:** Deutsch und Englisch, umgeschaltet mit `text::set_german`.
- **Tempo messen:** `cargo run -p space --release --example read -- <Ordner>`. Er wird nur gelesen.
- **Erfundene Daten** für Bilder und Tests: `tree::Builder` und `Session::invent`.
