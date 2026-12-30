use super::*;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use space::tree::{Builder, Kind};
use space::{Left, Mark, Outcome};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn view() -> View {
    let stays = |tree: &Tree, ids: &[u32]| -> Vec<Option<String>> {
        ids.iter().map(|&i| (tree.name(i) == "bleibt").then(|| "Das braucht das System.".into())).collect()
    };
    View::new(Arc::new(stays), || {})
}

fn picture_of(v: &mut View, width: u16, height: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| v.draw(f, f.area())).unwrap();
    term.backend().to_string()
}

fn picture(v: &mut View) -> String {
    picture_of(v, 110, 20)
}

/// As in a program, everything is drawn before the next key.
fn press(v: &mut View, keys: &[KeyCode]) {
    for &k in keys {
        picture(v);
        v.key(k.into());
        // the question comes from another thread
        settle(v);
    }
}

fn settle(v: &mut View) {
    let since = Instant::now();
    v.collect();
    // from then on it is up to the program
    while v.is_waiting() && v.session.going().next().is_none() {
        assert!(since.elapsed().as_secs() < 20);
        std::thread::sleep(Duration::from_millis(2));
        v.collect();
        v.actions = v.actions();
    }
}

/// Does what the view asks for, as a program would.
fn obey(v: &mut View) -> Vec<Action> {
    let actions = v.actions();
    for a in &actions {
        if let Action::Delete { paths, .. } = a {
            let gone = |path: &PathBuf| {
                if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) }.unwrap();
                Outcome { path: path.clone(), left: Left::Nothing, why: None }
            };
            v.session.deleted(paths.iter().map(gone).collect());
        }
    }
    settle(v);
    actions
}

fn folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = space::scan::tidy(dir.path().to_str().unwrap());
    (dir, path)
}

/// The whole way through without a terminal: read, walk, search, delete, go back to the drives.
#[test]
fn a_session() {
    let (_keep, dir) = folder();
    std::fs::create_dir_all(dir.join("bilder").join("tief")).unwrap();
    std::fs::write(dir.join("bilder").join("tief").join("urlaub.jpg"), vec![1; 90_000]).unwrap();
    std::fs::write(dir.join("notiz.txt"), vec![1; 9_000]).unwrap();
    std::fs::write(dir.join("bleibt"), vec![1; 5_000]).unwrap();
    let mut v = view();
    // so small a folder may be read before the picture is drawn: nobody asks for the result until then
    v.session.go_to(&dir);
    let mut term = Terminal::new(TestBackend::new(110, 20)).unwrap();
    term.draw(|f| v.paint(f, f.area())).unwrap();
    assert!(term.backend().to_string().contains("abbrechen"));
    settle(&mut v);
    let p = picture(&mut v);
    assert!(p.contains("▸ bilder") && p.contains("notiz.txt") && p.contains("3 Dateien") && p.contains("1/3"), "{p}");

    // down into the folder and back out, where it is still the chosen one
    press(&mut v, &[KeyCode::Enter, KeyCode::Right]);
    assert!(picture(&mut v).contains("▸ urlaub.jpg"));
    press(&mut v, &[KeyCode::Left]);
    assert!(picture(&mut v).contains("▸ tief"));

    // a letter that is a command elsewhere belongs to the search
    press(&mut v, &[KeyCode::Char('/'), KeyCode::Char('d'), KeyCode::Backspace, KeyCode::Char('n')]);
    press(&mut v, &[KeyCode::Char('o')]);
    let p = picture(&mut v);
    assert!(p.contains("/no") && p.contains("▸ notiz.txt") && !p.contains("urlaub"), "{p}");
    press(&mut v, &[KeyCode::Enter, KeyCode::Enter]);
    assert!(v.show == Show::Folders && v.at == 1 && v.actions().is_empty());

    // only a clear yes deletes
    press(&mut v, &[KeyCode::Delete]);
    assert!(picture(&mut v).contains("In den Papierkorb?"));
    press(&mut v, &[KeyCode::Down]);
    assert!(v.session.question().is_none() && v.actions().is_empty());
    press(&mut v, &[KeyCode::Char('D'), KeyCode::Enter]);
    assert!(v.actions().is_empty(), "for good it takes more than Enter");
    press(&mut v, &[KeyCode::Delete, KeyCode::Enter]);
    assert!(picture(&mut v).contains("Kommt in den Papierkorb"));
    assert_eq!(obey(&mut v), [Action::Delete { paths: vec![dir.join("notiz.txt")], way: Way::Bin }]);
    let p = picture(&mut v);
    assert!(p.contains("im Papierkorb") && p.contains("2/2"), "{p}");
    // what the system needs is not even asked about
    press(&mut v, &[KeyCode::Delete]);
    let p = picture(&mut v);
    assert!(p.contains("Das braucht das System.") && p.contains("bleibt") && v.session.question().is_none(), "{p}");

    // reading a folder again finds what is new
    press(&mut v, &[KeyCode::Esc, KeyCode::Home, KeyCode::Enter]);
    std::fs::write(dir.join("bilder").join("neu.bin"), vec![1; 200_000]).unwrap();
    press(&mut v, &[KeyCode::Char('r')]);
    assert!(picture(&mut v).contains("▸ neu.bin"));
    press(&mut v, &[KeyCode::Char('o'), KeyCode::Char('e'), KeyCode::Char('c')]);
    let path = dir.join("bilder").join("neu.bin");
    let copy = Action::Copy(path.display().to_string());
    assert_eq!(v.actions(), [Action::Open(path.clone()), Action::Reveal(path), copy]);

    press(&mut v, &[KeyCode::Left, KeyCode::Left]);
    assert!(v.session.tree().is_none() && picture(&mut v).contains("Welches Laufwerk?"));
    // now they are for the program
    for k in [KeyCode::Esc, KeyCode::Char('q'), KeyCode::Tab, KeyCode::Char('1')] {
        assert!(!v.key(k.into()), "{k:?}");
    }
}

#[test]
fn duplicates_and_deleting_for_good() {
    let (_keep, dir) = folder();
    std::fs::create_dir_all(dir.join("alt")).unwrap();
    let old = std::time::SystemTime::now() - Duration::from_secs(90_000);
    for (name, what) in [("alt/a.jpg", 1), ("neu.jpg", 1), ("alt/b.jpg", 1), ("x.bin", 2), ("y.bin", 2), ("z", 3)] {
        std::fs::write(dir.join(name), vec![what; 9_000 * what as usize]).unwrap();
        if name.starts_with("alt") {
            std::fs::File::options().write(true).open(dir.join(name)).unwrap().set_modified(old).unwrap();
        }
    }
    let mut v = view();
    v.dup_least = 1;
    v.go_to(&dir);
    settle(&mut v);
    press(&mut v, &[KeyCode::Char('u')]);
    let p = picture(&mut v);
    assert!(p.contains("3 ×") && p.contains("2 ×") && p.contains("1/5") && !p.contains(" z "), "{p}");

    // all copies of a file: that is said, and Enter is not enough
    while v.marked.len() < 5 {
        press(&mut v, &[KeyCode::Char(' ')]);
    }
    press(&mut v, &[KeyCode::Char('D')]);
    let p = picture(&mut v);
    assert!(p.contains("Endgültig löschen?") && p.contains("keine Datei übrig bleibt: 2"), "{p}");
    press(&mut v, &[KeyCode::Enter]);
    assert!(v.actions().is_empty() && v.marked.len() == 5);

    // the newest of each stays
    press(&mut v, &[KeyCode::Char('a'), KeyCode::Char('a')]);
    assert!(v.marked.len() == 3 && picture(&mut v).contains("3 markiert"));
    v.key(KeyEvent::new(KeyCode::Delete, KeyModifiers::SHIFT));
    settle(&mut v);
    assert!(!picture(&mut v).contains("übrig bleibt"));
    // nothing goes yet, and when it is given up here, that is said
    v.key(KeyCode::Char('j').into());
    assert!(v.info(80).to_string().starts_with("Kopien werden geprüft …  Esc bricht ab"), "{}", v.info(80));
    v.key(KeyCode::Esc.into());
    assert!(picture(&mut v).contains("Nichts wurde gelöscht.") && v.actions().is_empty());
    press(&mut v, &[KeyCode::Char('D'), KeyCode::Char('j')]);
    assert!(picture(&mut v).contains("Wird gelöscht …"));
    obey(&mut v);
    let p = picture(&mut v);
    assert!(p.contains("(3) gelöscht") && p.contains("Keine Duplikate"), "{p}");
    let there = |name: &str| dir.join(name).exists();
    assert!(there("neu.jpg") && there("z") && !there("alt/a.jpg") && !there("alt/b.jpg"));

    // reading again looks again, and back leads to the folders
    std::fs::copy(dir.join("neu.jpg"), dir.join("kopie.jpg")).unwrap();
    press(&mut v, &[KeyCode::Char('r')]);
    assert!(picture(&mut v).contains("kopie.jpg") && v.rows.len() == 2);
    press(&mut v, &[KeyCode::Esc]);
    assert!(v.show == Show::Folders && picture(&mut v).contains("alt"));
}

/// `X:` ─ gross (a.bin 60, tief ─ b.bin 30), bleibt 10
fn invented() -> View {
    let mut b = Builder::new("X:");
    let big = b.add(0, "gross", Kind::Folder, 0);
    b.add(big, "a.bin", Kind::File(60), 0);
    let deep = b.add(big, "tief", Kind::Folder, 0);
    b.add(deep, "b\x1b[2J.bin", Kind::File(30), 0);
    b.add(0, "bleibt", Kind::File(10), 0);
    let mut v = view();
    v.session.invent(Vec::new(), b.build(), Duration::from_secs(1));
    v.session.read("X:".as_ref());
    v
}

#[test]
fn fits_into_any_window() {
    let mut v = invented();
    for (w, h) in [(1, 1), (3, 2), (12, 4), (40, 8), (300, 90)] {
        for show in [Show::Folders, Show::Files, Show::Dups] {
            v.show(show);
            picture_of(&mut v, w, h);
            v.session.ask(vec![1, 2, 3, 4], Way::ForGood);
            settle(&mut v);
            picture_of(&mut v, w, h);
            v.key(KeyCode::Esc.into());
        }
        // a real one, never finished
        let mut real = view();
        real.go_to(".".as_ref());
        picture_of(&mut real, w, h);
        real.session.stop();
    }
}

#[test]
fn signs_and_names_from_outside() {
    let mut v = invented();
    let path = PathBuf::from("X:").join("gross");
    v.session.set_marks(vec![Mark { path: path.clone(), text: "Kann weg".into(), bytes: 90, id: 5 }]);
    let p = picture(&mut v);
    assert!(p.contains("[90 B] gross") && p.contains("Kann weg, 90 B") && p.contains("m zum Fund"), "{p}");
    press(&mut v, &[KeyCode::Char('m'), KeyCode::Down, KeyCode::Char('m')]);
    assert_eq!(v.actions(), [Action::Mark(5)]);
    v.go_to(&path.join("tief"));
    assert!(picture(&mut v).contains("▸ tief"));
    v.show(Show::Files);
    assert!(!picture(&mut v).contains('\x1b'), "a name commands no terminal");
}

#[test]
fn why_it_failed_is_seen_with_any_path() {
    let mut b = Builder::new("X:");
    let deep = (0..9).fold(0, |at, _| b.add(at, "ein Ordner mit langem Namen", Kind::Folder, 0));
    let id = b.add(deep, "Rechnung.pdf", Kind::File(9), 0);
    let tree = b.build();
    let path = tree.path_of(id);
    let mut v = view();
    v.session.invent(Vec::new(), tree, Duration::ZERO);
    v.go_to(&path);
    settle(&mut v);
    press(&mut v, &[KeyCode::Delete, KeyCode::Enter]);
    let why = "Hier geht es nicht in den Papierkorb. Endgültig löschen: Umschalt+Entf.";
    v.session.deleted(vec![Outcome { path, left: Left::All, why: Some(why.into()) }]);
    settle(&mut v);
    let p = picture_of(&mut v, 80, 12);
    assert!(p.contains(why) && p.contains("Rechnung.pdf"), "{p}");
}

/// All of what stayed and the whole reason, not only the first line of the first one. What stayed is still marked.
#[test]
fn everything_that_stayed_can_be_read() {
    let mut b = Builder::new("X:");
    let dir = b.add(0, "Fotos", Kind::Folder, 0);
    let ids: Vec<u32> = (0..12).map(|i| b.add(dir, &format!("bild {i}.jpg"), Kind::File(900 - i), 0)).collect();
    let mut v = view();
    v.session.invent(Vec::new(), b.build(), Duration::ZERO);
    v.session.read("X:".as_ref());
    v.session.invent_dups(vec![space::dups::Group { size: 900, ids }]);
    v.show(Show::Dups);
    press(&mut v, &[KeyCode::Char('a'), KeyCode::Char('D'), KeyCode::Char('j')]);
    let Some(Action::Delete { paths, .. }) = v.actions().pop() else { panic!() };
    let why = "Ein anderes Programm benutzt es gerade: Fotoanzeige und Sicherung. Bitte schließen und noch einmal \
        versuchen.";
    let kept = paths[1..].iter().map(|p| Outcome { path: p.clone(), left: Left::All, why: Some(why.into()) });
    let gone = Outcome { path: paths[0].clone(), left: Left::Nothing, why: None };
    v.session.deleted(kept.chain([gone]).collect());
    settle(&mut v);
    let p = picture_of(&mut v, 60, 14);
    assert!(
        p.contains("Nicht alles") && p.contains("noch einmal") && p.contains("versuchen.") && p.contains("1–"),
        "{p}"
    );
    let mut seen = p;
    for _ in 0..4 {
        press(&mut v, &[KeyCode::PageDown]);
        seen += &picture_of(&mut v, 60, 14);
    }
    for path in &paths[1..] {
        assert!(seen.contains(path.file_name().unwrap().to_str().unwrap()), "{path:?} in {seen}");
    }
    assert_eq!(v.marked.len(), 10, "the one that went is no longer marked, the others are");
    press(&mut v, &[KeyCode::Esc]);
    assert!(v.message.is_none() && v.show == Show::Dups);
}

/// Of duplicates each has a reason of its own, as it names the copy that is missing.
#[test]
fn as_many_reasons_as_files_do_not_hold_it_up() {
    let mut v = invented();
    let problems = |i| (format!("Die Kopie fehlt: {}", i % 25_000), PathBuf::from(format!("X:/{i}")));
    v.told(space::Report { done: String::new(), problems: (0..50_000).map(problems).collect() }, "Nicht alles");
    let lines = &v.message.as_ref().unwrap().lines;
    let texts: Vec<&str> = lines.iter().map(|l| &*l.1).collect();
    assert_eq!(texts[..4], ["Die Kopie fehlt: 0", "X:/0", "X:/25000", "Die Kopie fehlt: 1"]);
    let paths = lines.iter().filter(|l| l.0 == crate::Kind::Path).count();
    assert_eq!((lines.len(), paths), (1000, 666));
    assert_eq!(texts[999], "… und weitere: 49.334");
    // in a narrow window the title gives way, not the count
    v.message.as_mut().unwrap().title = "Nicht alles ließ sich löschen".into();
    let p = picture_of(&mut v, 40, 12);
    assert!(p.contains("1–9/1000 ") && p.contains("Nicht") && p.contains('…'), "{p}");
}

/// The names of an ordinary folder, in the narrowest window people have.
#[test]
fn nothing_is_cut_off_without_a_sign() {
    let mut b = Builder::new("X:");
    let data = b.add(0, "AppData", Kind::Folder, 0);
    b.add(data, "x", Kind::File(9 << 30), 0);
    let locked = b.add(0, "System Volume Information", Kind::Folder, 0);
    b.flag(locked, space::tree::DENIED);
    let films = b.add(0, "OneDrive", Kind::Folder, 0);
    let photos = b.add(films, "Bilder und Filme von allen Reisen", Kind::Folder, 0);
    let ids: Vec<u32> = (0..12)
        .map(|i| b.add(photos, &format!("Fotos von Oma und Opa im Sommer in Norwegen {i}.jpg"), Kind::File(4 << 20), 0))
        .collect();
    ids.iter().for_each(|&i| b.flag(i, space::tree::CLOUD));
    let mut v = view();
    v.session.set_marks(vec![Mark {
        path: "X:/AppData".into(),
        text: "Kann gefahrlos weg".into(),
        bytes: 3 << 30,
        id: 1,
    }]);
    v.session.invent(Vec::new(), b.build(), Duration::ZERO);
    v.session.read("X:".as_ref());
    v.collect();
    let p = picture_of(&mut v, 80, 20);
    for text in ["[3,0 GB] AppData", "Kann gefahrlos weg, 3,0 GB", "System Volume Information", "(kein Zugriff)"] {
        assert!(p.contains(text), "{text}: {p}");
    }
    // in the narrowest window the name comes first, and the line above says the rest
    v.at = v.rows.iter().position(|&id| id == locked).unwrap();
    let p = picture_of(&mut v, 40, 20);
    assert!(p.contains("System V…rmation") && p.contains("Kein Zugriff"), "{p}");
    v.show(Show::Files);
    press(&mut v, &[KeyCode::Down, KeyCode::Down]);
    let p = picture_of(&mut v, 80, 20);
    for i in 0..12 {
        assert!(p.contains(&format!("n {i}.jpg (Cloud)")), "{i}: {p}");
    }
    assert!(p.contains("…") && p.contains("len Reisen ") && p.contains("Löschen gilt überall"), "{p}");
    assert!(p.lines().next().unwrap().contains("\"X:"), "the list is about everything: {p}");
    v.session.invent_dups(vec![space::dups::Group { size: 4 << 20, ids }]);
    v.show(Show::Dups);
    let p = picture_of(&mut v, 80, 20);
    assert!(p.matches("len Reisen ").count() >= 12, "which copy lies where: {p}");
    // the question says it all as well
    press(&mut v, &[KeyCode::Char('a'), KeyCode::Char('d')]);
    let p = picture_of(&mut v, 80, 20);
    assert!(p.contains("Verschwindet auch in der Cloud und auf anderen Geräten: 11"), "{p}");
}

#[test]
fn a_question_shows_the_whole_reason() {
    let why = "Hier liegen installierte Programme. Bitte über den Reiter Programme entfernen, damit nichts davon \
        zurückbleibt.";
    let stays = move |tree: &Tree, ids: &[u32]| -> Vec<Option<String>> {
        ids.iter().map(|&i| (tree.name(i) == "bleibt").then(|| why.into())).collect()
    };
    let mut v = invented();
    v.session = Session::new(Arc::new(stays), || {});
    let mut b = Builder::new("X:");
    let ids = ["bleibt", "geht"].map(|n| b.add(0, n, Kind::File(9), 0));
    v.session.invent(Vec::new(), b.build(), Duration::ZERO);
    v.session.read("X:".as_ref());
    v.collect();
    v.session.ask(ids.into(), Way::ForGood);
    settle(&mut v);
    for (w, h) in [(60, 24), (80, 14), (120, 20)] {
        let p = picture_of(&mut v, w, h);
        for text in ["Bleibt stehen: bleibt.", "zurückbleibt.", "j ja"] {
            assert!(p.contains(text), "{w}: {text}: {p}");
        }
    }
}

#[test]
fn all_keys_are_listed_somewhere() {
    let mut v = invented();
    assert!(picture_of(&mut v, 80, 20).contains("? alle Tasten"));
    press(&mut v, &[KeyCode::Char('?')]);
    let p = picture_of(&mut v, 80, 24);
    for text in ["öffnen", "im Ordner zeigen", "Pfad kopieren", "endgültig löschen", "neu einlesen"] {
        assert!(p.contains(text), "{p}");
    }
    press(&mut v, &[KeyCode::Char('D')]);
    assert!(v.message.is_none() && v.session.question().is_none(), "that key only closed it");
}

#[test]
fn keys_give_way_in_a_narrow_window() {
    let mut v = invented();
    let wide = picture_of(&mut v, 200, 10);
    assert!(wide.contains("bewegen") && wide.contains("⇧Entf löschen") && wide.contains("c Pfad kopieren"), "{wide}");
    let narrow = picture_of(&mut v, 76, 10);
    for key in ["u Duplikate", "Entf Papierkorb", "/ suchen"] {
        assert!(narrow.contains(key), "{narrow}");
    }
    for show in [Show::Folders, Show::Files, Show::Dups] {
        v.show(show);
        let narrowest = picture_of(&mut v, 40, 10);
        assert!(narrowest.contains("Entf Papierkorb  ? alle Tasten"), "{narrowest}");
    }
}

/// In the narrowest window people have it is still clear which drive is which, and what the keys do.
#[test]
fn drives_have_names_in_a_narrow_window() {
    let drive = |path: &str, label: &str, free: u64| space::scan::Drive {
        path: path.into(),
        label: label.into(),
        total: 1000 << 30,
        free: free << 30,
        ..Default::default()
    };
    let mut v = view();
    let drives =
        vec![drive("C:\\", "Windows", 60), drive("D:\\", "Daten von allen Rechnern", 400), drive("E:\\", "", 999)];
    v.session.invent(drives, Builder::new("C:\\").build(), Duration::ZERO);
    let p = picture_of(&mut v, 40, 10);
    for text in
        ["C:\\  Windows", "D:\\  Date…nern", "E:\\", "94,0 %", "60,0 GB frei", "Enter einlesen  g Ordner angeben"]
    {
        assert!(p.contains(text), "{text}: {p}");
    }
    let p = picture_of(&mut v, 80, 10);
    assert!(p.contains("Daten von allen Rechnern") && p.contains('█'), "{p}");

    // none at all, and nothing that still looks for one
    let mut v = view();
    v.session.invent(Vec::new(), Builder::new("C:\\").build(), Duration::ZERO);
    assert!(picture_of(&mut v, 40, 10).contains("Kein Laufwerk gefunden"));
}

/// What a line above the list says is there to its end, as well as the way to stop.
#[test]
fn hints_are_whole_in_a_narrow_window() {
    let mut v = invented();
    settle(&mut v);
    press(&mut v, &[KeyCode::Char('d'), KeyCode::Enter]);
    let p = picture_of(&mut v, 40, 10);
    assert!(p.contains("Kommt in den Papierkorb …") && p.contains("0/1  Esc bricht ab"), "{p}");
    let Some(Action::Delete { paths, .. }) = v.actions().pop() else { panic!() };
    v.session.deleted(vec![Outcome { path: paths[0].clone(), left: Left::Nothing, why: None }]);
    settle(&mut v);
    let p = picture_of(&mut v, 40, 10);
    let (a, b) = ("90 B im Papierkorb. Der Platz wird frei,", "sobald er geleert ist.");
    assert!(p.contains(a) && p.contains(b), "{p}");
    v.show(Show::Files);
    press(&mut v, &[KeyCode::Up]);
    assert!(picture_of(&mut v, 24, 10).contains("Größte Dateien   1 Datei"));
}

/// Every column but the bar and the share, which go with what an entry takes up.
#[test]
fn a_key_sorts_by_the_next_column() {
    // Beta 25 (one file, new), alpha 30 (two files, old), c 5
    let mut b = Builder::new("X:");
    let beta = b.add(0, "Beta", Kind::Folder, 0);
    let alpha = b.add(0, "alpha", Kind::Folder, 0);
    for (dir, name, size, time) in [
        (beta, "c.txt", 25, 900_000_000),
        (alpha, "b.txt", 20, 1),
        (alpha, "a.bin", 10, 5),
        (0, "d.log", 5, 500_000_000),
    ] {
        b.add(dir, name, Kind::File(size), time);
    }
    let mut v = view();
    v.session.invent(Vec::new(), b.build(), Duration::ZERO);
    v.session.read("X:".as_ref());
    v.collect();
    let names = |v: &View| {
        let tree = v.session.tree().unwrap();
        v.rows.iter().map(|&i| tree.name(i).into_owned()).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(names(&v), "alpha Beta d.log");
    assert!(picture(&mut v).contains("Belegt ▼"));
    press(&mut v, &[KeyCode::Down]);
    let beta = v.rows[v.at];
    let (next, turn) = (KeyCode::Char('t'), KeyCode::Char('T'));
    for (key, head, wanted) in [
        (next, "Name ▲", "alpha Beta d.log"),
        (turn, "Name ▼", "d.log Beta alpha"),
        (next, "Geändert ▼", "Beta d.log alpha"),
        (next, "Dateien ▼", "alpha Beta d.log"),
        (turn, "Dateien ▲", "d.log Beta alpha"),
        (next, "Belegt ▼", "alpha Beta d.log"),
        (turn, "Belegt ▲", "d.log Beta alpha"),
    ] {
        press(&mut v, &[key]);
        assert_eq!(names(&v), wanted, "{head}");
        assert_eq!(v.rows[v.at], beta, "the same stays chosen");
        // in the narrowest window as well one sees by what
        for width in [40, 80, 110] {
            let p = picture_of(&mut v, width, 10);
            assert!(p.contains(head) && p.matches(['▲', '▼']).count() == 1 && p.contains("Beta"), "{width}: {p}");
        }
    }
    // each list has its own
    press(&mut v, &[KeyCode::Char('f')]);
    assert_eq!(names(&v), "c.txt b.txt a.bin d.log");
    press(&mut v, &[next]);
    assert_eq!(names(&v), "a.bin b.txt c.txt d.log");
    let p = picture(&mut v);
    assert!(p.contains("Alle Dateien") && !p.contains("Größte"), "{p}");
    press(&mut v, &[next, next]);
    assert!(picture(&mut v).contains("Größte Dateien") && names(&v) == "c.txt b.txt a.bin d.log");
    let id = |v: &View, name: &str| v.rows[names(v).split(' ').position(|n| n == name).unwrap()];
    let pairs = [["b.txt", "a.bin"], ["d.log", "c.txt"]].map(|pair| pair.map(|n| id(&v, n)).to_vec());
    v.session.invent_dups(pairs.map(|ids| space::dups::Group { size: 5, ids }).into());
    v.show(Show::Dups);
    press(&mut v, &[next]);
    assert_eq!(names(&v), "a.bin b.txt c.txt d.log");
    press(&mut v, &[turn]);
    assert_eq!(names(&v), "d.log c.txt b.txt a.bin");
    press(&mut v, &[next]);
    assert!(names(&v).starts_with("c.txt d.log"));
    for (width, head) in [(40, "Geändert ▼"), (110, "Geändert ▼")] {
        let p = picture_of(&mut v, width, 10);
        assert!(p.contains(head) && p.contains("2 ×"), "{p}");
    }
    // where hardly anything fits, the entries matter more than the heads
    assert!(!picture_of(&mut v, 40, 7).contains('▼'));
    // at the drives there is nothing to sort, and in the search it is a letter
    press(&mut v, &[KeyCode::Char('/'), next]);
    assert_eq!(v.query, "t");
    press(&mut v, &[KeyCode::Esc, KeyCode::Esc]);
    assert!(v.session.tree().is_none() && !v.key(next.into()));
}

/// `cargo test -p space-terminal pictures -- --ignored --nocapture` shows how it looks.
#[test]
#[ignore = "to look at"]
fn pictures() {
    let mut v = invented();
    v.session.set_marks(vec![Mark { path: "X:/gross".into(), text: "Kann weg".into(), bytes: 90, id: 5 }]);
    println!("{}", picture(&mut v));
    v.show(Show::Files);
    println!("{}", picture(&mut v));
    v.session.ask(vec![1, 5], Way::ForGood);
    settle(&mut v);
    println!("{}", picture(&mut v));
    println!("{}", picture(&mut view()));
    let drive = space::scan::Drive { path: "X:".into(), total: 200, free: 60, ..Default::default() };
    let tree = v.session.tree().unwrap().clone();
    v = view();
    v.session.invent(vec![drive], (*tree).clone(), Duration::from_secs(1));
    v.session.set_marks(vec![Mark { path: "X:/gross/tief".into(), text: "Kann weg".into(), bytes: 30, id: 5 }]);
    v.session.read("X:".as_ref());
    println!("{}", picture_of(&mut v, 80, 12));
    press(&mut v, &[KeyCode::Char('?')]);
    println!("{}", picture_of(&mut v, 80, 24));
    press(&mut v, &[KeyCode::Esc, KeyCode::Down, KeyCode::Char('d')]);
    println!("{}", picture_of(&mut v, 80, 12));
}

/// What cannot be read must not be answered with yes, and whoever types on while a question comes up has not read it.
#[test]
fn the_question_is_seen_as_a_whole_or_nothing_goes() {
    let (_keep, dir) = folder();
    let long = format!("e {}.bin", "langer Name ".repeat(8));
    let names = ["a.bin", "b.bin", "c.bin", "d.bin", &long, "bleibt"];
    for (i, name) in names.iter().enumerate() {
        std::fs::write(dir.join(name), vec![i as u8 / 3; 9_000]).unwrap();
    }
    let mut v = view();
    v.dup_least = 1;
    v.go_to(&dir);
    settle(&mut v);
    press(&mut v, &[KeyCode::Char('u')]);
    press(&mut v, &[KeyCode::Char(' '); 6]);
    v.key(KeyCode::Char('D').into());
    settle(&mut v);
    v.key(KeyCode::Char('j').into());
    assert!(v.actions().is_empty() && v.session.question().is_some(), "it was not on the screen yet");
    // the sentences without the frame, however they are broken into rows
    let asked = |v: &mut View, width: u16, height: u16| {
        let p = picture_of(v, width, height);
        let inside = |l: &str| Some(format!("{} ", l.split_once('│')?.1.rsplit_once('│')?.0));
        let framed: String = p.lines().filter_map(inside).collect();
        let words = if framed.is_empty() { p.replace('"', " ") } else { framed };
        (words.split_whitespace().collect::<Vec<_>>().join(" "), p)
    };
    for (width, height) in [(80, 12), (80, 14), (46, 14), (72, 10), (110, 30)] {
        let (text, p) = asked(&mut v, width, height);
        for part in ["weitere: ", "KB · 5 Dateien", "Das braucht das System.", "rückgängig machen.", "j ja Esc nein"]
        {
            assert!(text.contains(part), "{part}\n{p}");
        }
        assert!(v.seen);
    }
    // too small for that: yes does nothing, but once there is room it can be said
    for (width, height) in [(80, 6), (40, 9), (12, 24), (1, 1)] {
        let (text, p) = asked(&mut v, width, height);
        assert!(width < 40 || text.contains("zu klein") && text.contains("Esc"), "{p}");
        v.key(KeyCode::Char('j').into());
        assert!(v.actions().is_empty() && v.session.question().is_some(), "{p}");
    }
    picture_of(&mut v, 80, 14);
    v.key(KeyCode::Char('j').into());
    settle(&mut v);
    assert_eq!(obey(&mut v).len(), 1);
    assert!(names.iter().filter(|name| dir.join(name).exists()).eq(&["bleibt"]));
}

/// The first yes did not know what the search found behind the question.
#[test]
fn a_search_ends_behind_the_question() {
    let mut b = Builder::new("X:");
    let ids = ["a", "b"].map(|name| b.add(0, name, Kind::File(9), 0));
    let mut v = view();
    v.session.invent(Vec::new(), b.build(), Duration::ZERO);
    v.go_to(Path::new("X:"));
    settle(&mut v);
    v.session.ask(ids.into(), Way::ForGood);
    settle(&mut v);
    picture(&mut v);
    v.session.invent_dups(vec![space::dups::Group { size: 9, ids: ids.into() }]);
    press(&mut v, &[KeyCode::Char('j')]);
    assert!(v.actions().is_empty() && picture(&mut v).contains("keine Datei übrig bleibt: 1"), "{}", picture(&mut v));
    press(&mut v, &[KeyCode::Char('j')]);
    assert_eq!(v.actions().len(), 1);
}

/// The program only asks what to do after a key, and the next one comes late. By then the copy that was to stay is gone, so
/// the other one must not go.
#[test]
fn a_yes_does_not_wait_for_the_next_key() {
    let (_keep, dir) = folder();
    ["a", "b"].iter().for_each(|name| std::fs::write(dir.join(name), vec![1; 9_000]).unwrap());
    let mut v = view();
    v.go_to(&dir);
    settle(&mut v);
    v.session.find_dups(1);
    settle(&mut v);
    let same: Vec<_> = v.session.groups().unwrap().iter().filter(|g| g.size == 9_000).collect();
    let (one, tree) = (same[0].ids[0], v.session.tree().unwrap());
    let other = if tree.name(one) == "a" { "b" } else { "a" };
    v.session.ask(vec![one], Way::ForGood);
    settle(&mut v);
    picture(&mut v);
    v.key(KeyCode::Char('j').into());
    assert_eq!(v.actions(), []);
    let since = Instant::now();
    while since.elapsed().as_millis() < 300 {
        std::thread::sleep(Duration::from_millis(100));
        picture(&mut v);
    }
    std::fs::remove_file(dir.join(other)).unwrap();
    // what was seen of it counts for a second, also when a busy computer looks late
    std::thread::sleep(Duration::from_millis(1200));
    v.key(KeyCode::Down.into());
    assert_eq!(v.actions(), []);
    settle(&mut v);
    assert!(v.actions().is_empty() && !v.session.is_busy() && picture(&mut v).contains("fehlt"), "{}", picture(&mut v));
}

#[test]
fn new_duplicates_take_a_new_search() {
    let (_keep, dir) = folder();
    std::fs::create_dir(dir.join("eins")).unwrap();
    std::fs::write(dir.join("eins/a"), vec![1; 9_000]).unwrap();
    let mut v = view();
    v.go_to(&dir);
    settle(&mut v);
    press(&mut v, &[KeyCode::Enter, KeyCode::Char('r')]);
    assert!(!picture(&mut v).contains("Neue Duplikate"), "nobody has looked for any");
    press(&mut v, &[KeyCode::Char('u'), KeyCode::Esc, KeyCode::Char('r')]);
    assert!(v.dir != 0 && picture(&mut v).contains("Neue Duplikate hier findet erst eine neue Suche"));
}

/// A program with a page of its own for the keys.
#[test]
fn help_can_be_left_to_the_program() {
    let mut v = view();
    v.own_help = true;
    assert!(!v.key(KeyCode::Char('?').into()) && v.message.is_none());
    v.own_help = false;
    assert!(v.key(KeyCode::Char('?').into()) && v.message.is_some());
}

#[test]
fn the_same_drive_stays_chosen() {
    let one =
        |p: &str| Drive { path: p.into(), label: String::new(), system: String::new(), total: 2, free: 1, local: true };
    let list = |paths: &str| paths.split_whitespace().map(one).collect::<Vec<_>>();
    let (mut drives, mut at) = (list("C D F"), 2);
    for (new, now) in [("C D E F Z", 3), ("C F", 1), ("C", 0), ("", 0), ("C D", 0)] {
        let chosen = drives.get(at).map(|d| d.path.clone());
        drives = list(new);
        at = still_at(&drives, chosen.as_deref(), at);
        assert_eq!(at, now, "{new}");
    }
}
