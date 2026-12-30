## Neu in 0.5.3

- **Speicherplatz, Einlesen mit Administratorrechten:** Solange das System danach fragt, steht das im Fenster. Für Laufwerke im Netz werden sie nicht mehr angeboten, dort helfen sie nicht. <!-- space-window -->

## New in 0.5.3

- **Disk space, reading with administrator rights:** While the system asks for them, the window says so. They are no longer offered for drives on the network, where they do not help. <!-- space-window -->

## Für Entwickler

- `space`: Ein Programm ohne Adminrechte kann einen Helfer lesen lassen: `Session::elevated` und `Session::read_elevated`, dazu `Found::send` und `Found::receive` für den Weg zwischen zwei Prozessen. Einzelheiten in der README von `space`.
- `space`: `Found` hat das neue Feld `admin`, `scan::Job` das Feld `asks`. `could_elevate` ist falsch, wenn schon mit Adminrechten gelesen wurde.

## Neu in 0.5.2

- Kleine Verbesserungen im Hintergrund

## New in 0.5.2

- Small improvements behind the scenes

## Für Entwickler

- Neuerungen: Bringt eine Version der Bausteine nur Technisches, steht in den Programmen der Hinweis auf ihr Update statt „Kleine Verbesserungen im Hintergrund“.

## Neu in 0.5.1

- Kleine Verbesserungen im Hintergrund

## New in 0.5.1

- Small improvements behind the scenes

## Für Entwickler

- Neuerungen: Programme übernehmen nur noch Punkte zu den Crates, die sie benutzen. Passt keiner, steht dort nur, dass die Bausteine aktualisiert sind. Dafür steht hinter jedem Punkt eine Angabe wie `<!-- space -->`, siehe `ablauf/README.md`.

## Neu in 0.5.0

- **Setup für alle Benutzer (Windows):** Es fragt nicht mehr nach dem Ordner, das Programm kommt immer in den Programmordner von Windows. Bestehende Installationen bleiben, wo sie sind. Wer nur für das eigene Konto installiert, wählt den Ordner weiter selbst.
- **Updates:** Suchen und Laden enden sofort mit „Abbrechen“ oder Esc. In kleinen Fenstern bleiben alle Knöpfe sichtbar, nur der Text rollt.
- **Alles sortieren:** Bei Ordnern, Dateien, Dateitypen und Duplikaten sortiert jetzt jede Spalte. Im Terminal wechselt die Taste t die Spalte, und ein großes T dreht die Reihenfolge um.
- **Esc bricht ab:** Einlesen, Vergleichen und Löschen enden damit wie mit dem Knopf „Abbrechen“.
- **Duplikate sicherer löschen:** Kurz vor dem Löschen sieht das Programm nach, ob die Datei, die bleiben soll, noch da und unverändert ist. Sonst bleiben auch die anderen.
- **Duplikate suchen:** Das braucht weniger Speicher, und das Fenster stockt nicht mehr, wenn ein Ordner neu eingelesen wurde.
- **Bildschirmleser und Tastatur:** Fenster, Fortschritt und Spaltenköpfe haben einen Namen, Ergebnisse werden angesagt. Ein Rahmen oder eine farbige Linie zeigt, welcher Spaltenkopf oder welche Trennlinie gerade gewählt ist. Auf farbigen Knöpfen ist der Rahmen deutlicher.
- **Schmale Terminals:** Namen von Laufwerken und Ordnern bleiben lesbar, Meldungen enden nicht mehr mitten im Wort.
- **Cloud-Dateien und Verknüpfungen (Windows):** Das Programm erkennt sie jetzt auch dann immer, wenn es mit Administratorrechten ein ganzes Laufwerk einliest.
- **Kein endloses Warten:** Geht im Hintergrund etwas schief, sagt die Ansicht das und bleibt bedienbar.
- **Ungewöhnliche Namen:** Zeilenumbrüche und unsichtbare Zeichen für die Schreibrichtung erscheinen im Fenster als Ersatzzeichen.
- **Pakete installieren (Linux):** Wer die Frage nach dem Passwort schließt, bekommt keine Fehlermeldung mehr.
- **Einstellungen:** Sind sie ein Link auf eine Datei, die gerade fehlt, bleibt der Link beim Speichern erhalten.
- **Bildschirmleser:** Bei Kästchen, Knöpfen und Auswahlpunkten neben einer Beschriftung wird jetzt beides vorgelesen, die Beschriftung und der eigene Text. Ein Knopf, der ein Tastenkürzel zeigt, nennt also auch das Kürzel.

## New in 0.5.0

- **Setup for all users (Windows):** It no longer asks for the folder, the program always goes into the program folder of Windows. Existing installations stay where they are. If you install only for your own account, you still choose the folder.
- **Updates:** Searching and downloading stop at once with “Cancel” or Esc. In small windows all buttons stay visible, only the text scrolls.
- **Sort everything:** For folders, files, file types and duplicates every column can now be sorted. In the terminal the key t changes the column, and a capital T reverses the order.
- **Esc cancels:** It stops reading, comparing and deleting, just like the “Cancel” button.
- **Delete duplicates more safely:** Right before deleting, the program checks that the file you keep is still there and unchanged. If not, the others stay as well.
- **Look for duplicates:** This needs less memory, and the window no longer stalls after a folder was read again.
- **Screen readers and keyboard:** Windows, progress and column titles have a name, results are announced. A frame or a coloured line shows which column title or dividing line is chosen at the moment. On coloured buttons the frame is easier to see.
- **Narrow terminals:** Names of drives and folders stay readable, messages no longer end in the middle of a word.
- **Cloud files and links (Windows):** The program now always recognises them, also when it reads a whole drive with administrator rights.
- **No endless waiting:** If something goes wrong in the background, the view says so and still reacts.
- **Unusual names:** Line breaks and invisible characters for the writing direction appear as a substitute character in the window.
- **Installing packages (Linux):** Closing the question for the password no longer leads to an error message.
- **Settings:** If they are a link to a file that is missing at the moment, the link is kept when saving.
- **Screen readers:** For checkboxes, buttons and options beside a label, both are now read aloud: the label and their own text. So a button that shows a shortcut also says which one it is.

## Für Entwickler

- CI: Antwortet der Ubuntu-Server beim Installieren von Paketen nicht, bricht der Schritt nach wenigen Minuten ab und versucht es bis zu dreimal (`ablauf/apt.sh`).
- Release: `neuerungen.yml` lässt sich mit `-f repo=<Programm>` zusammen mit dem Release starten und wartet darauf.
- `look`: `name_dialog` nennt dem Bildschirmleser die Überschrift eines eigenen `egui::Modal`. `dialog` macht das selbst. Farbige Knöpfe haben mit der Tastatur einen zweiten Rahmen innen. Gespeicherte Bilder davon im Test neu erzeugen.
- `files`: `marks` (Windows) erkennt Verknüpfungen und Cloud-Dateien aus Attributen und Kennung. `mounts` und `Mount::is_network` (Linux) lesen die Mount-Tabelle, `space` benutzt sie mit.
- **Umstellen, `space`:** Sind Duplikate betroffen, kommt `Action::Delete` erst nach einer Prüfung im Hintergrund, und zwar von `Session::go_ahead`. Wer eine eigene Ansicht auf `Session` hat, fragt `go_ahead` nach jedem `news` und löscht dann sofort: Eine Sekunde nach dem Ende der Prüfung wird neu geprüft, nach drei Malen bleibt alles liegen. `Session::stop_delete` bricht ab. `News::Deleted` nennt den Grund, wenn etwas bleibt. Einlesen, Zurückholen und ein neues `ask` schließen eine offene Frage. `search::By` kennt neu `Folder`.
- **Umstellen, `space-terminal`:** `actions()` auch nach jedem `draw` abholen, nicht nur nach einer Taste. Sonst werden Duplikate nicht gelöscht, und es kommt eine Meldung.
- `space`: Solange `Session::is_checking` gilt, wird geprüft und noch nichts gelöscht.
- `space-terminal`: Die Tasten `t` und `T` gehören jetzt der Ansicht. Listen haben eine Zeile mit Spaltenköpfen. Wer die Ansicht im Test mit einem gespeicherten Textbild vergleicht, erzeugt es neu.
- Ablauf: `neuerungen_mergen.py` mergt nur noch mit `--mergen`. `rust-pakete.yml` baut ohne Zwischenspeicher. Programme mit eigenem Ablauf fürs Release stellen das selbst ein.
- `look`: Steht in `row` etwas mit eigenem Text, heißt es im Elementbaum „Beschriftung eigener Text“, vorher nur „Beschriftung“. Wer es im Test nur über die Beschriftung sucht, passt den Namen an. Auswahllisten, Schieberegler und Textfelder heißen wie bisher, ihr Inhalt steht im Wert.

## Neu in 0.4.19

- Kleine Verbesserungen im Hintergrund

## New in 0.4.19

- Small improvements behind the scenes

## Für Entwickler

- Release: Die gesammelten Neuerungen mergt jetzt `neuerungen.yml` hier für alle Repos. Programme brauchen das Secret `ABLAUF_APP_KEY` nicht mehr, die GitHub-App muss nur im Repo installiert sein.

## Neu in 0.4.18

- Kleine Verbesserungen im Hintergrund

## New in 0.4.18

- Small improvements behind the scenes

## Für Entwickler

- `files`: Bricht beim Durchlaufen eines Ordners ein Thread mit einer Panik ab, hören die anderen sofort auf. Bisher arbeiteten sie manchmal erst alles ab, was sie noch hatten, und die Panik kam entsprechend spät an.

## Neu in 0.4.17

- **Gesperrte Ordner in Linux:** Verrät ein Ordner nur die Namen seiner Dateien, gilt er selbst als nicht lesbar. Bisher zählte jede Datei darin als eigener Ordner.

## New in 0.4.17

- **Locked folders on Linux:** If a folder only tells the names of its files, the folder itself counts as not readable. So far every file in it counted as a folder of its own.

## Neu in 0.4.16

- **Duplikate gezielter suchen:** Die Suche lässt sich auf den gewählten Ordner beschränken, und die Funde lassen sich nach jeder Spalte sortieren.
- **Duplikate schneller markieren:** Im Fenster gibt es dafür ein Menü: alle bis auf die neueste oder die älteste, oder alle in einem bestimmten Ordner. Von jeder Datei bleibt eine übrig. Darüber steht, wie viele Dateien zu viel sind.
- **Gesperrte Ordner:** Die Ansicht sagt, wie viele Ordner sich nicht lesen ließen.
- **Löschfrage im Terminal:** Ein Ja zählt erst, wenn die ganze Frage zu sehen war. Ist das Terminal dafür zu klein, steht das da.
- **Netzlaufwerke:** Antwortet eines nicht, bleibt das Programm beim Einlesen trotzdem bedienbar.
- Wird beim Löschen inzwischen bekannt, dass von weiteren Duplikaten keines übrig bliebe, kommt die Frage noch einmal.

## New in 0.4.16

- **Look for duplicates where it matters:** The search can be limited to the chosen folder, and what it finds can be sorted by every column.
- **Mark duplicates faster:** The window has a menu for it: all but the newest or the oldest, or all in a certain folder. One of each file stays. Above the list you see how many files are superfluous.
- **Locked folders:** The view says how many folders could not be read.
- **Question before deleting in the terminal:** A yes only counts once the whole question was on the screen. If the terminal is too small for that, it says so.
- **Network drives:** If one does not answer, the program still reacts while reading it.
- If it turns out in the meantime that none would be left of further duplicates, the question comes once more.

## Für Entwickler

- `space`: `scan::plain`, `long_path`, `mounts`; `Session::restore`, `undo`, `find_dups_in`, `sort_dups`, `known`, `going`, `denied`; `dups::start_in`, `Which`, `spare`, `spare_folders`. Neu ist die Meldung `News::Restored`.
- `space-window`: Rückgängig mit Knopf und Strg+Z, sobald `session.restore` gesetzt ist. `View::read` liest wie nach einem Klick.
- `space-terminal`: `View::own_help` überlässt `?` dem Programm, `keys()` nennt alle Tasten. `bar`, `entry_name` und `folder_of` sind öffentlich, für Listen ohne Ansicht.

## Neu in 0.4.15

- Kleine Verbesserungen im Hintergrund

## New in 0.4.15

- Small improvements behind the scenes

## Für Entwickler

- `files`: Alle Aufrufe teilen sich höchstens 23 Threads, die bleiben. Bisher entstanden für jeden größeren Ordner neue, und was andere Bibliotheken je Thread anlegen (etwa Grafiktreiber), blieb danach als Speicher belegt. Viele kleine Ordner nacheinander gehen deutlich schneller. `walk_with` nimmt mit dem aufrufenden Thread höchstens 24.
- `files`: `map` verteilt eigene Arbeit auf dieselben Threads.
- `files`: `Place::into_bin` legt einen Ordner als Ganzes in den Papierkorb, samt Verknüpfungen und leeren Ordnern, wenn das Programm jeden Eintrag darin freigibt. Sonst bleibt alles, wie es ist, und `Stays` nennt den Grund.
- `files`: `Place::open_flat_if` nimmt für Dateien direkt darin auch die Wurzel eines Laufwerks an.

## Neu in 0.4.14

- **Updates über das Setup:** Wurde das Programm in Windows mit dem Setup installiert, bringt ein Update jetzt alles mit, auch neue Menüpunkte und Verknüpfungen, und in den Windows-Einstellungen steht die richtige Version. Ihre Antworten von der ersten Installation gelten weiter. Gefragt wird nur, wenn eine Option neu dazukommt.
- **Für alle Benutzer:** Das Setup fragt beim ersten Mal, ob es nur für Sie oder für alle Benutzer dieses Computers installiert. Für alle braucht es Administratorrechte, auch bei jedem Update.

## New in 0.4.14

- **Updates through the setup:** If the program was installed with the setup on Windows, an update now brings everything along, including new menu items and shortcuts, and the Windows settings show the right version. Your answers from the first installation still apply. You are only asked when there is a new option.
- **For all users:** The first time, the setup asks whether to install just for you or for all users of this computer. For all users it needs administrator rights, also for every update.

## Für Entwickler

- `rust-aufraeumen.yml` wartet mit dem Merge, bis GitHub ihn zulässt. Bisher scheiterte es, wenn eine Pflichtprüfung erst nach anderen startet und deshalb noch nicht gemeldet war.
- `installer/basis.iss` kennt `/UPDATE=1`. Die Update-Funktion startet damit das Setup aus dem Release, wenn das Programm damit installiert wurde, wartet und startet die neue Version. Startet sie nicht, kommt im eigenen Konto die vorige zurück. Einzelne Programmdateien und Versionen mit älterem Setup tauscht sie weiter selbst. Am Programm ist dafür nichts zu ändern.
- Eine neue Option in `[Tasks]` erscheint beim nächsten Update von selbst.
- Mit „für alle“ läuft auch `[Code]` und `[Run]` eines Programms mit Administratorrechten. Wer dort `HKCU` benutzt, nimmt `HKA`. Wer das nicht will, setzt vor dem Einbinden `PrivilegesRequiredOverridesAllowed=commandline`.

## Neu in 0.4.13

- Kleine Verbesserungen im Hintergrund

## New in 0.4.13

- Small improvements behind the scenes

## Für Entwickler

- `rust-aufraeumen.yml` scheitert nicht mehr, wenn während eines Release ein weiterer PR nach `main` kommt. Es übernimmt dann erst den neuen Stand.
- Neuer Baustein [`files`](https://github.com/DcBexter/rust-bausteine/blob/main/crates/files/README.md): `measure` und `walk` für Ordner, `Place` und `remove` zum sicheren Löschen, endgültig oder in den Papierkorb, dazu `drives` und `tree`. Verknüpfungen werden nie verfolgt, Platzhalter von Cloud-Programmen unter Windows nie heruntergeladen oder gelöscht. Welche Orte erlaubt sind, entscheidet das Programm.
- `packaging/entfernen.sh` kommt in die Linux-Pakete und läuft beim Entfernen, etwa um Zeitpläne herauszunehmen.
- Neue Eingabe `terminal-dateien` in `rust-pakete.yml`: weitere Dateien für das Paket nur fürs Terminal.
- `installer/basis.iss`: Mit `#define Pfad "bin"` kommt dieser Ordner auf Wunsch in den PATH und beim Entfernen wieder heraus.
- Die Linux-Pakete entstehen in AlmaLinux 9 und brauchen nur noch glibc 2.34. Damit laufen sie auch auf Red Hat Enterprise Linux, AlmaLinux und Rocky Linux ab Version 9, probiert werden sie zusätzlich auf AlmaLinux 9 und 10. Den Punkt für die Neuerungen schreibt jedes Programm selbst, das seine Pakete mit `rust-pakete.yml` baut.
- Neue Eingabe `terminal` in `rust-pakete.yml`: Mit `terminal: <programm>-cli` entsteht ein eigenes Paket ohne Fenster-Bibliotheken, etwa für Server. Das Programm muss `--help` kennen und dabei mit 0 enden. Die Update-Funktion lädt die passende Datei, auch wenn jemand nur das Archiv fürs Terminal benutzt.
- Neuer Baustein [`space`](https://github.com/DcBexter/rust-bausteine/blob/main/crates/space/README.md), herausgelöst aus Platzwart: Laufwerke und Ordner einlesen, durchsuchen, Duplikate finden, Kachelkarte zeichnen. Dazu die fertigen Ansichten `space-window` für egui und `space-terminal` für ratatui. Sie löschen, öffnen und starten nichts selbst, sondern sagen dem Programm, was jemand will.
- `files`: `walk_with` liefert je Thread einen eigenen Zustand zurück. `Entry` nennt dazu Nummern der Ordner (`number`, `within`), gemeinsame Kennung mehrerer Namen einer Datei (`file`), Verstecktes (`hidden`) und nicht lesbare Ordner (`unread`). Mit vielen Threads verteilt sich die Arbeit am Ende eines Ordners besser.
- `look`: `open_context_menu` öffnet ein Kontextmenü mit der Tastatur.

## Neu in 0.4.12

- **Fenster „Über“:** In kleinen Programmfenstern stehen die Knöpfe zum Schließen und zum Suchen nach Updates immer unten im Blick. Nur der Text darüber wird gescrollt.
- **Menüs:** Häkchen und Punkte sind deutlich zu erkennen. Was eingeschaltet ist, ist farbig gefüllt.

## New in 0.4.12

- **The window "About":** In small program windows the buttons to close it and to look for updates always stay in sight at the bottom. Only the text above them scrolls.
- **Menus:** Check marks and dots are easy to see. What is on is filled with colour.

## Für Entwickler

- `rust-aufraeumen.yml` mergt den PR mit den gesammelten Neuerungen auf geschütztem `main` wieder selbst, wenn das Programm ihm das Secret `app-key` der GitHub-App „Rusty-Release-Ablauf“ gibt. Ohne das Secret bleibt es beim Freigeben von Hand.
- `rust-release.yml` weist mit einem signierten Nachweis die Herkunft jeder Datei eines Release nach. Dafür bekommt der Job `release` im Programm `id-token: write` und `attestations: write`. Ohne sie läuft das Release wie bisher.
- `ablauf/sonar.ps1` begrenzt SonarQube auf 3,5 GB Speicher, damit mehrere Prüfungen zugleich Docker nicht lahmlegen.
- `look::menu_check` und `look::menu_radio` ersetzen `ui.checkbox` und `ui.radio` in Menüs.
- `look::BandButton` und `look::band_group` sind ein Menüband mit Symbolen und Text. In einer `menu_bar` werden daraus Menüs mit denselben Einträgen.

## Neu in 0.4.11

- **Dialoge mit der Tastatur:** Ein Dialog öffnet im ersten Eingabefeld oder auf seinem Hauptknopf, und die Eingabetaste drückt ihn. Fragt er, ob etwas endgültig gelöscht werden soll, liegt sie auf „Abbrechen“. Danach ist man wieder bei dem Knopf, von dem man kam.
- **Menüs mit der Tastatur:** Nach Eingabetaste oder Esc geht es mit Tab beim Menü weiter statt oben im Fenster.
- **Besser zu sehen und zu hören:** Eine geöffnete Auswahl behält ihren Rand, in Menüs ist Ausgewähltes deutlich hervorgehoben, der Balken beim Herunterladen zeigt auch, wie weit es noch ist, und Bildschirmleser nennen auch Kästchen in Zeilen ohne Beschriftung.
- **Klarere Hinweise beim Update:** Ist die Seite gestört, von der die Updates kommen, steht das jetzt da, statt nach der Internetverbindung zu fragen. Bricht eine Suche oder ein Update unerwartet ab, sagt das Fenster es verständlich.
- **Fenster „Über“, „Was ist neu?“ und „Andere Version installieren“:** Sie zeigen immer einen Scrollbalken, wenn es noch mehr zu sehen gibt, und ragen in sehr kleinen Programmfenstern nicht mehr über den Rand.
- **Einstellungen:** Sie werden auch dann gespeichert, wenn mehrere Fenster zugleich speichern und der Rechner stark ausgelastet ist.
- **Update bei mehreren Fenstern:** Lässt es sich nicht einspielen, weil noch ein anderes Fenster des Programms offen ist, steht das jetzt da, mit dem nächsten Schritt. Installieren zwei Fenster gleichzeitig, kommen sie sich nicht mehr in die Quere.
- **Update und Virenscanner:** Hält ein Virenscanner die neue Version kurz fest, wartet das Update, statt abzubrechen. Klappt es am Ende nicht, kommt die bisherige Version zurück, und wenn selbst das nicht geht, sagt das Fenster, dass man das Programm neu herunterladen muss.
- **„Über“ und „Was ist neu?“:** Sie bleiben offen, wenn man sie mit gehaltener Eingabetaste aus dem Menü öffnet. Schließt man sie mit der Tastatur, geht es dort weiter, wo man vorher war.
- **Update-Fenster mit der Tastatur:** Wer „Was ist neu?“ mit der Eingabetaste schließt und sie noch einmal drückt, installiert nicht mehr versehentlich die neue Version, deren Fenster gerade erschienen ist. Geht dieses Fenster nach dem Start auf, während man noch tippt, löst das ebenfalls nichts mehr aus: Außer Esc wirkt darin erst dann eine Taste, wenn man eine Sekunde lang nichts gedrückt hat.
- **Tastatur besser zu sehen:** Knöpfe und Kästchen, die man mit Tab oder den Pfeiltasten erreicht hat, haben jetzt einen deutlichen Rand, ebenso Einträge in aufgeklappten Auswahllisten und „Lizenztext anzeigen“ im Fenster „Über“. Links werden wie bisher unterstrichen.

## New in 0.4.11

- **Dialogs with the keyboard:** A dialog opens in its first field or on its main button, and Enter presses that button. When it asks whether to delete something for good, Enter means "Cancel". Afterwards you are back at the button you came from.
- **Menus with the keyboard:** After Enter or Esc, Tab goes on from the menu instead of from the top of the window.
- **Easier to see and hear:** An open choice keeps its border, what is selected in a menu stands out clearly, the bar of a download also shows how far it still has to go, and screen readers also name checkboxes in rows without a label.
- **Clearer messages when updating:** When the site the updates come from has a problem, the notice now says so instead of asking about the internet connection. If a search or an update breaks off unexpectedly, the window says so in plain words.
- **The windows "About", "What is new?" and "Install another version":** They always show a scroll bar when there is more to see, and in very small program windows they no longer reach beyond the edge.
- **Settings:** They are saved even when several windows save at once on a very busy computer.
- **Updating with several windows:** If an update cannot be installed because another window of the program is still open, the message now says so and names the next step. Two windows installing at the same time no longer get in each other's way.
- **Updates and virus scanners:** If a virus scanner holds the new version for a moment, the update waits instead of giving up. If it does not work out in the end, the version before comes back, and if even that fails, the window says that the program has to be downloaded again.
- **"About" and "What is new?":** They stay open when opened from the menu with Enter held down. Closed with the keyboard, they take you back to where you were.
- **Update windows with the keyboard:** Closing "What is new?" with Enter and pressing it once more no longer installs by accident the new version whose window has just appeared. If that window comes up after the start while you are still typing, this no longer sets anything off either: apart from Esc, no key works in it until you have pressed nothing for a second.
- **Keyboard easier to follow:** Buttons and checkboxes you reach with Tab or the arrow keys now have a clear border, and so do entries in open choice lists and "Show the licence text" in the window "About". Links are underlined as before.

## Für Entwickler

- `look::dialog` setzt den Anfangsfokus selbst und wertet die Eingabetaste aus, auch aus einem Feld heraus. Eigener Code dafür kann weg. Wer Enter im Dialog weiter selbst abfragt, achtet darauf, dass nicht beides etwas auslöst.
- `look::modal_keyboard` ist neu, für eigene `egui::Modal`: Am Anfang des Inhalts aufgerufen, gibt es den Fokus nach dem Schließen zurück, schließt offene Menüs und lässt gehaltenes Enter nur einmal zählen.
- Öffnen Knöpfe in Listenzeilen einen Dialog, gehört jede Zeile in `push_id`. Sonst landet der Fokus nach dem Löschen einer Zeile auf dem Nachbarknopf.
- `look`: Knöpfe und Kästchen mit Fokus oder beim Drücken haben jetzt den Rand in der Textfarbe statt in der Akzentfarbe, wie in den Menüs. Ein `egui::CollapsingHeader` zeigt den Fokus nur mit `.show_background(true)`.
- `settings`: Der Schutz unlesbarer Dateien vor dem Überschreiben gilt jetzt für relative und absolute Pfade zu derselben Datei und endet nach gelungenem Speichern. Über Links greift er nicht.
- `settings`: Muss die Datei direkt beschrieben werden, weil im Ordner keine neue entstehen darf, wird sie vorher nicht mehr geleert. Ein Stromausfall in diesem Moment hinterlässt keine leere Datei.
- `update`: Eine schon vorhandene `….neu` neben dem Programm wird entfernt und neu angelegt, statt in sie oder durch einen Link in eine fremde Datei zu schreiben. `TEXTS` hat zwei neue Einträge („Another window of the program is in the way. …“ und „The work broke off unexpectedly. …“). Programme mit eigenen Übersetzungen ergänzen sie, sonst steht dort Englisch.
- `ablauf/sonar.ps1` liest alle Befunde statt der ersten 500, bricht nach 30 Sekunden ab, wenn Docker nicht antwortet, und schreibt auch Fehler des Scanners nach `target/sonar.log`.
- `ablauf/sonar.ps1` prüft jede Sprache mit dem vollen Profil von SonarQube, bisher nur Rust. In Programmen mit Python, JavaScript oder HTML können dadurch neue Befunde erscheinen.
- `rust-aufraeumen.yml` gibt das Token nur noch dem Schritt, der pusht. Für die Programme ändert sich nichts.
- `rust.json`: Schließt Renovate eine Sicherheitslücke in einer fremden Bibliothek, beginnt der PR mit `fix:` und zählt für die nächste Version. Andere Updates zählen weiter nicht.

## Neu in 0.4.10

- **Was ist neu:** Die Neuerungen aller Versionen stehen jetzt in einem großen Fenster im Programm. Ein Link darunter führt zu den Versionen auf GitHub.

## New in 0.4.10

- **What is new:** What changed in every version is now shown in a large window inside the program. A link below it leads to the versions on GitHub.

## Für Entwickler

- `Updater::whats_new` öffnet das Fenster „Was ist neu?“. Menüpunkte, die bisher die Seite auf GitHub öffnen, rufen es stattdessen auf. Das Über-Fenster hat dafür einen Knopf.

## Neu in 0.4.9

- Kleine Verbesserungen im Hintergrund

## New in 0.4.9

- Small improvements behind the scenes

## Für Entwickler

- `look::menu_button` und `look::context_menu` ersetzen `ui.menu_button` und `response.context_menu`: Ein Menü, das nicht ins Fenster passt, lässt die Menüleiste frei und rollt bis zum letzten Eintrag. Für ein eigenes `egui::Popup::menu` gibt es `look::menu_rows`. Programme müssen ihre Aufrufe umstellen, sonst ändert sich dort nichts.

## Neu in 0.4.8

- Kleine Verbesserungen im Hintergrund

## New in 0.4.8

- Small improvements behind the scenes

## Für Entwickler

- Ablauf: Auf geschütztem `main` versucht `rust-aufraeumen.yml` nicht mehr, seinen PR selbst zu mergen. Der Lauf endet grün und nennt den PR, den ein Mensch freigibt und mergt. `actions: write` braucht der Job nicht mehr.
- Pakete: `.deb` und `.rpm` verlangen `libvulkan` nicht mehr, unter Linux zeichnen die Programme mit OpenGL.

## Neu in 0.4.7

- Kleine Verbesserungen im Hintergrund

## New in 0.4.7

- Small improvements behind the scenes

## Für Entwickler

- Neues Feature `window`: `rust_bausteine::window::run` öffnet das Fenster in OpenGL und in Windows ohne Grafiktreiber in DirectX 12. Die Titelleiste behält in Windows die Farbe des Programms, auch in weiteren Fenstern und nach einer Änderung in den Windows-Einstellungen. Beim Programm bleibt `eframe` mit `default-features = false`, `wgpu` und `winit` entfallen.

## Neu in 0.4.6

- **Updates:** Reißt die Verbindung ab, meldet das Programm es nach 15 Sekunden, statt bis zu einer halben Stunde zu warten.
- **Neuerungen:** Die Stichworte im Update-Fenster sind fett und so schneller zu finden.
- **Vorlesen:** Wird das Fenster mit allen Versionen vorgelesen, nennt jeder Knopf seine Version.
- **Kleine Fenster:** Die Knöpfe im Über-Fenster werden nicht mehr abgeschnitten, und die Tabulatortaste rollt dort zu allem, was sie erreicht.
- **Ränder:** Leere Kästchen, Felder und Knöpfe heben sich deutlicher vom Hintergrund ab.
- **Fedora, openSUSE und Arch:** Dateinamen in weiteren Schriften, etwa Georgisch, erscheinen auch dort, wenn DejaVu installiert ist.

## New in 0.4.6

- **Updates:** When the connection breaks off, the program says so after 15 seconds instead of waiting for up to half an hour.
- **What is new:** The key words in the update window are bold and quicker to find.
- **Screen readers:** In the window with all versions, every button says which version it installs.
- **Small windows:** The buttons of the About window are no longer cut off, and the Tab key scrolls to everything it reaches there.
- **Borders:** Empty checkboxes, fields and buttons stand out more clearly from the background.
- **Fedora, openSUSE and Arch:** File names in further scripts such as Georgian show there too when DejaVu is installed.

## Für Entwickler

- Ablauf: `rust-aufraeumen.yml` nimmt `pruefungen: ''` für Repos, deren `main` Prüfungen verlangt, die nur ein PR auslöst. Es entsteht dann nur der Branch, den PR legt ein Mensch an.
- Der Ablauf kennt nur noch `version = "0.0.0"` in `Cargo.toml`. Nummern von Hand, das Release über einen Tag und `packaging/neuerungen.md` gibt es nicht mehr. `rust-pakete.yml` braucht deshalb immer `version`.
- Der Name eines Programms darf Umlaute enthalten, bisher fand es dann keine Updates.
- Nach einem Update im Terminal bleibt unter Linux keine Datei `….alt` liegen.
- Wird ein alter Release-Lauf nach einer neueren Version ganz wiederholt, bricht er ab.

## Neu in 0.4.5

- Kleine Verbesserungen im Hintergrund

## New in 0.4.5

- Small improvements behind the scenes

## Für Entwickler

- Nach einem Release auf geschütztem `main` merged sich der PR mit den gesammelten Neuerungen wieder von selbst.

## Neu in 0.4.4

- **Kästchen in Menüs:** Leere Kästchen und Auswahlpunkte sind in Menüs wieder zu sehen.

## New in 0.4.4

- **Checkboxes in menus:** Empty checkboxes and option buttons can be seen in menus again.

## Für Entwickler

- Kästchen in Menüs: Kommt mit `look::menu_bar` von selbst. Programme mit `egui::MenuBar` steigen darauf um.
- Ablauf: Mit `version = "0.0.0"` in `Cargo.toml` ergibt sich die Nummer aus den PR-Titeln, die Neuerungen kommen aus einzelnen Dateien im Ordner `neuerungen`. Umstellen: [Anleitung](https://github.com/DcBexter/rust-bausteine/blob/main/ablauf/README.md#nummer-und-neuerungen). Ein Release entsteht damit nur noch auf Zuruf. Programme mit einer Nummer von Hand laufen weiter wie bisher.
- Selbst gebaute Programme mit der Version `0.0.0` suchen beim Start nicht nach Updates.

## Neu in 0.4.3

- Kleine Verbesserungen im Hintergrund

## New in 0.4.3

- Small improvements behind the scenes

## Für Entwickler

- Neues Feature `settings`, im Code `rust_bausteine::settings`: Einstellungen laden und speichern, ohne eine beschädigte oder gesperrte Datei zu überschreiben. Beschreibung in der [Anleitung](https://github.com/DcBexter/rust-bausteine/blob/main/crates/app-settings/README.md).
- Ablauf: `ablauf/sonar.ps1` prüft ein Programm mit SonarQube auf dem eigenen Rechner. Im Programm bleibt nur der Aufruf.

## Neu in 0.4.2

- **Hinweis auf neue Versionen:** Gibt es eine neue Version, öffnet sich nach dem Start einmal ein Fenster dazu. Mit „Später“ schließt es sich, der blaue Knopf bleibt.

## New in 0.4.2

- **Notice about new versions:** When there is a new version, a window about it opens once after the start. “Later” closes it, and the blue button stays.

## Für Entwickler

- Das Fenster für Updates geht nach `start` von selbst auf, einmal je Version und nie anstelle eines offenen. Anzupassen ist nur etwas, wenn das Programm zeitweise nicht ersetzt werden darf: `Event::Install` dann ablehnen.

## Neu in 0.4.1

- Kleine Verbesserungen im Hintergrund

## New in 0.4.1

- Small improvements behind the scenes

## Für Entwickler

- Installer: `#define OhneLizenz` für Repos ohne `LICENSE`, `#define Modus32` für Programme, deren früheres Setup nicht im 64-Bit-Modus lief, `#define Repo`, wenn das Repo anders heißt als die Programmdatei.

## Neu in 0.4.0

- An den Fenstern der Programme ändert sich nichts.

## New in 0.4.0

- Nothing changes in the windows of the programs.

## Für Entwickler

- `look::fonts()` ist öffentlich: Programme mit eigenen Schriften ergänzen diese Liste und rufen danach `ctx.set_fonts` auf. Anzupassen ist nichts.

## Neu in 0.3.1

- Kleine Verbesserungen im Hintergrund

## New in 0.3.1

- Small improvements behind the scenes

## Für Entwickler

- Ablauf: `packaging/pakete.sh` legt weitere Dateien für das Release bereit, `packaging/pruefen.sh` prüft Eigenes unter Linux.
- Ablauf und Installer: `datei` und `Datei` für Namen mit Umlauten. Lizenzen eingebetteter Schriften kommen aus `packaging/<Name>-LICENSE.txt`.

## Neu in 0.3.0

- **Einheitliches Aussehen:** Die Fenster für Updates und über das Programm haben jetzt dieselben Farben, Knöpfe und Abstände wie der Rest des Programms, auch in der dunklen Ansicht.

## New in 0.3.0

- **Consistent look:** The windows for updates and about the program now have the same colours, buttons and spacing as the rest of the program, in dark mode too.

## Für Entwickler

- Neues Feature `look`, im Code `rust_bausteine::look`: Farben hell und dunkel, Schriften, feste Abstände, Bausteine und eine Prüfung für den eigenen Quelltext. Beschreibung in [DESIGN.md](https://github.com/DcBexter/rust-bausteine/blob/main/crates/egui-look/DESIGN.md).
- `egui-app-update` nimmt Farben, Knöpfe und Abstände von dort. An seiner Schnittstelle ändert sich nichts.

## Neu in 0.2.0

- **Hinweis auf neue Versionen:** Der blaue Knopf „Version … ist da“ hat links und rechts mehr Platz und sieht in allen Programmen gleich aus.

## New in 0.2.0

- **Notice about new versions:** The blue button “Version … is here” has more room on both sides and looks the same in every program.

## Für Entwickler

- Das Repo heißt jetzt `rust-bausteine` und enthält alle gemeinsamen Crates. Programme binden `rust-bausteine` mit dem Feature `update` ein, im Code heißt es `rust_bausteine::update`.
- `Updater::button` zeichnet den Knopf für neue Versionen und öffnet das Fenster dazu.
