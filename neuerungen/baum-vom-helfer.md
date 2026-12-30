## Neu

- **Speicherplatz, Einlesen mit Administratorrechten:** Solange das System danach fragt, steht das im Fenster. Für Laufwerke im Netz werden sie nicht mehr angeboten, dort helfen sie nicht. <!-- space-window -->

## New

- **Disk space, reading with administrator rights:** While the system asks for them, the window says so. They are no longer offered for drives on the network, where they do not help. <!-- space-window -->

## Für Entwickler

- `space`: Ein Programm ohne Adminrechte kann einen Helfer lesen lassen: `Session::elevated` und `Session::read_elevated`, dazu `Found::send` und `Found::receive` für den Weg zwischen zwei Prozessen. Einzelheiten in der README von `space`.
- `space`: `Found` hat das neue Feld `admin`, `scan::Job` das Feld `asks`. `could_elevate` ist falsch, wenn schon mit Adminrechten gelesen wurde.
