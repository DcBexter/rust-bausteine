## Neu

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

## New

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

## Für Entwickler

- `look`: `name_dialog` nennt dem Bildschirmleser die Überschrift eines eigenen `egui::Modal`. `dialog` macht das selbst. Farbige Knöpfe haben mit der Tastatur einen zweiten Rahmen innen. Gespeicherte Bilder davon im Test neu erzeugen.
- `files`: `marks` (Windows) erkennt Verknüpfungen und Cloud-Dateien aus Attributen und Kennung. `mounts` und `Mount::is_network` (Linux) lesen die Mount-Tabelle, `space` benutzt sie mit.
- **Umstellen, `space`:** Sind Duplikate betroffen, kommt `Action::Delete` erst nach einer Prüfung im Hintergrund, und zwar von `Session::go_ahead`. Wer eine eigene Ansicht auf `Session` hat, fragt `go_ahead` nach jedem `news` und löscht dann sofort: Eine Sekunde nach dem Ende der Prüfung wird neu geprüft, nach drei Malen bleibt alles liegen. `Session::stop_delete` bricht ab. `News::Deleted` nennt den Grund, wenn etwas bleibt. Einlesen, Zurückholen und ein neues `ask` schließen eine offene Frage. `search::By` kennt neu `Folder`.
- **Umstellen, `space-terminal`:** `actions()` auch nach jedem `draw` abholen, nicht nur nach einer Taste. Sonst werden Duplikate nicht gelöscht, und es kommt eine Meldung.
- `space`: Solange `Session::is_checking` gilt, wird geprüft und noch nichts gelöscht.
- `space-terminal`: Die Tasten `t` und `T` gehören jetzt der Ansicht. Listen haben eine Zeile mit Spaltenköpfen. Wer die Ansicht im Test mit einem gespeicherten Textbild vergleicht, erzeugt es neu.
- Ablauf: `neuerungen_mergen.py` mergt nur noch mit `--mergen`. `rust-pakete.yml` baut ohne Zwischenspeicher. Programme mit eigenem Ablauf fürs Release stellen das selbst ein.
