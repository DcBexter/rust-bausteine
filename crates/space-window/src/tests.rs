use super::*;
use egui::accesskit::Role;
use egui::{Rect, vec2};
use egui_kittest::{Harness, kittest::NodeT, kittest::Queryable};
use egui_look::Density;
use space::tree::{Builder, Kind};
use space::{Left, Mark, Outcome};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The program around the view: only counts what it is asked for.
struct Program {
    view: View,
    asked: Vec<Action>,
    frames: usize,
}

type Rig<'a> = Harness<'a, Program>;

fn nothing_stays(_: &Tree, ids: &[u32]) -> Vec<Option<String>> {
    vec![None; ids.len()]
}

fn rig<'a>(size: egui::Vec2, stays: Stays, begin: impl FnOnce(&mut View)) -> Rig<'a> {
    let ctx = Context::default();
    let mut program = Program { view: View::new(&ctx, stays), asked: Vec::new(), frames: 0 };
    begin(&mut program.view);
    let draw = |ui: &mut Ui, p: &mut Program| {
        p.frames += 1;
        let actions = p.view.show(ui);
        p.asked.extend(actions);
    };
    let mut rig = Harness::builder()
        .with_size(size)
        .with_context_setup(|ctx| egui_look::set_up(ctx, Density::Normal))
        .build_ui_state(draw, program);
    rig.run_steps(3);
    rig
}

/// Until nothing is going on any more, whichever thread it is on.
fn until(rig: &mut Rig, done: impl Fn(&View) -> bool) {
    let since = Instant::now();
    while !done(&rig.state().view) {
        assert!(since.elapsed().as_secs() < 20, "it takes too long");
        std::thread::sleep(Duration::from_millis(3));
        rig.run_steps(1);
    }
    rig.run_steps(2);
}

fn key(rig: &mut Rig, m: Modifiers, k: Key) {
    rig.key_press_modifiers(m, k);
    rig.run_steps(3);
}

/// `X:` ─ gross (a.bin 60, tief ─ b.bin 30), text.txt 10, and 40 small ones
fn sample() -> Tree {
    let mut b = Builder::new("X:");
    let big = b.add(0, "gross", Kind::Folder, 0);
    b.add(big, "a.bin", Kind::File(60 << 20), 1_700_000_000);
    let deep = b.add(big, "tief", Kind::Folder, 0);
    b.add(deep, "b.bin", Kind::File(30 << 20), 1_700_000_000);
    b.add(0, "text.txt", Kind::File(10 << 20), 1_700_000_000);
    for i in 0..40 {
        b.add(0, &format!("klein{i}.log"), Kind::File(1000 + i), 1_700_000_000);
    }
    b.build()
}

fn shown<'a>(tree: Tree, size: egui::Vec2) -> Rig<'a> {
    let mut rig = rig(size, Arc::new(nothing_stays), |view| {
        view.session.invent(Vec::new(), tree, Duration::ZERO);
        view.session.read("X:".as_ref());
    });
    until(&mut rig, |v| v.tiles.tex.is_some() && v.tiles.rx.is_none());
    rig
}

fn row(rig: &Rig, start: &str) -> Rect {
    let mut rows = rig.get_all_by_role(Role::Row);
    let hit = rows.find(|n| n.accesskit_node().label().is_some_and(|l| l.starts_with(start)));
    hit.unwrap_or_else(|| panic!("no row {start}")).rect()
}

fn click(rig: &mut Rig, at: egui::Pos2, button: egui::PointerButton) {
    rig.hover_at(at);
    rig.run_steps(1);
    for pressed in [true, false] {
        rig.event(egui::Event::PointerButton { pos: at, button, pressed, modifiers: Modifiers::NONE });
        rig.run_steps(1);
    }
    rig.run_steps(3);
}

#[test]
fn distances_and_colours_are_shared() {
    egui_look::check::sources(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
    egui_look::check::sources(concat!(env!("CARGO_MANIFEST_DIR"), "/examples"));
}

/// The whole way through on real files, by keyboard: read, choose, delete, search, find duplicates.
#[test]
fn a_session() {
    let dir = tempfile::tempdir().unwrap();
    let dir = space::scan::tidy(dir.path().to_str().unwrap());
    std::fs::create_dir_all(dir.join("weg/tief")).unwrap();
    for (f, n) in [("weg/a.bin", 90_000), ("weg/tief/b.bin", 50_000), ("bleibt.txt", 70_000), ("gleich.txt", 70_000)] {
        std::fs::write(dir.join(f), vec![7; n]).unwrap();
    }
    let path = dir.clone();
    let stays = |tree: &Tree, ids: &[u32]| -> Vec<Option<String>> {
        ids.iter().map(|&i| (i == tree.root).then(|| "Das ist alles.".into())).collect()
    };
    let mut rig = rig(vec2(1280.0, 800.0), Arc::new(stays), |view| {
        view.settings.dup_least = 1;
        view.go_to(&path);
    });
    until(&mut rig, |v| v.session.tree().is_some());
    assert_eq!(rig.state().view.rows.len(), 4);
    let name = |rig: &Rig| {
        let view = &rig.state().view;
        view.session.tree().unwrap().name(view.sel.cur).into_owned()
    };
    // the largest is the folder, right below the first row
    key(&mut rig, Modifiers::NONE, Key::ArrowDown);
    assert_eq!(name(&rig), "weg");
    key(&mut rig, Modifiers::NONE, Key::ArrowRight);
    assert_eq!(rig.state().view.rows.len(), 6);
    key(&mut rig, Modifiers::NONE, Key::ArrowRight);
    assert_eq!(name(&rig), "a.bin");
    key(&mut rig, Modifiers::NONE, Key::ArrowLeft);
    // what lies in a chosen folder goes with it and does not count twice
    key(&mut rig, Modifiers::SHIFT, Key::End);
    let view = &rig.state().view;
    assert!(view.sel.ids.len() == 5 && view.sel.sum.0 == 3, "{:?}", view.sel.sum);
    key(&mut rig, Modifiers::NONE, Key::Home);
    key(&mut rig, Modifiers::NONE, Key::Delete);
    until(&mut rig, |v| v.message.is_some());
    rig.get_by_label("Das ist alles.");
    key(&mut rig, Modifiers::NONE, Key::Enter);
    assert!(rig.state().view.message.is_none());

    key(&mut rig, Modifiers::NONE, Key::ArrowDown);
    key(&mut rig, Modifiers::SHIFT, Key::Delete);
    until(&mut rig, |v| v.session.question().is_some());
    rig.get_by_label_contains("Endgültig löschen?");
    // Enter on the fresh question means no
    key(&mut rig, Modifiers::NONE, Key::Enter);
    assert!(rig.state().view.session.question().is_none() && rig.state().asked.is_empty());
    key(&mut rig, Modifiers::SHIFT, Key::Delete);
    until(&mut rig, |v| v.session.question().is_some());
    rig.get_by_role_and_label(Role::Button, "Endgültig löschen").click();
    rig.run_steps(3);
    let paths = vec![dir.join("weg")];
    assert_eq!(rig.state().asked, [Action::Delete { paths: paths.clone(), way: Way::ForGood }]);
    // the program is at it
    rig.state_mut().view.session.deleted_so_far(1);
    rig.run_steps(1);
    rig.get_by_label("Wird gelöscht: 1 von 1");
    rig.get_by_label("Abbrechen").click();
    rig.run_steps(2);
    assert_eq!(rig.state().asked[1], Action::StopDelete);
    std::fs::remove_dir_all(dir.join("weg")).unwrap();
    let gone = Outcome { path: paths[0].clone(), left: Left::Nothing, why: None };
    rig.state_mut().view.session.deleted(vec![gone]);
    until(&mut rig, |v| !v.session.is_busy());
    let view = &rig.state().view;
    assert_eq!((view.rows.len(), view.session.tree().unwrap().node(0).files), (3, 2));
    assert!(view.note.contains("gelöscht"), "{}", view.note);

    // the search takes the keyboard, and what is typed there deletes nothing
    key(&mut rig, Modifiers::COMMAND, Key::F);
    rig.event(egui::Event::Text("bleibt".into()));
    rig.run_steps(2);
    key(&mut rig, Modifiers::NONE, Key::Delete);
    until(&mut rig, |v| v.tab == Tab::Files && v.files.hits.found == 1);
    assert_eq!(rig.state().asked.len(), 2);
    key(&mut rig, Modifiers::NONE, Key::Escape);
    until(&mut rig, |v| v.files.hits.found == 2);

    rig.get_by_role_and_label(Role::Tab, "Duplikate").click();
    rig.run_steps(2);
    rig.get_by_label("Alles durchsuchen").click();
    rig.run_steps(1);
    until(&mut rig, |v| v.session.groups().is_some_and(|g| g.len() == 1));
    rig.get_by_label("Markieren").click();
    rig.run_steps(3);
    rig.get_by_label_contains("Alle bis auf die neueste").click();
    rig.run_steps(3);
    assert_eq!(rig.state().view.sel.sum.0, 1);
    // only once the copy that stays was looked at, the program hears of it
    key(&mut rig, Modifiers::SHIFT, Key::Delete);
    until(&mut rig, |v| v.session.question().is_some());
    rig.get_by_role_and_label(Role::Button, "Endgültig löschen").click();
    until(&mut rig, |v| v.session.going().count() == 1);
    assert!(matches!(&rig.state().asked[2..], [Action::Delete { paths, .. }] if paths.len() == 1));
    rig.state_mut().view.session.deleted(Vec::new());
    until(&mut rig, |v| !v.session.is_busy());
    rig.get_by_label("Neu einlesen (F5)").click();
    rig.run_steps(1);
    until(&mut rig, |v| !v.session.is_busy());
    assert!(rig.state().view.sel.ids.is_empty() && rig.state().view.session.groups().is_none());
}

/// Another tab is in front, or the window is minimized: nobody shows the view for a while after the yes. By then the copy
/// that was to stay is gone, so the other one must not go.
#[test]
fn a_yes_does_not_wait_for_the_view_to_be_shown() {
    let dir = tempfile::tempdir().unwrap();
    let dir = space::scan::tidy(dir.path().to_str().unwrap());
    ["a", "b"].iter().for_each(|name| std::fs::write(dir.join(name), vec![7; 9_000]).unwrap());
    let path = dir.clone();
    let mut rig = rig(vec2(1280.0, 800.0), Arc::new(nothing_stays), |view| view.go_to(&path));
    until(&mut rig, |v| v.session.tree().is_some());
    rig.state_mut().view.session.find_dups(1);
    until(&mut rig, |v| v.session.groups().is_some_and(|g| g.len() == 1));
    let session = &mut rig.state_mut().view.session;
    let one = session.groups().unwrap()[0].ids[0];
    let other = if session.tree().unwrap().name(one) == "a" { "b" } else { "a" };
    session.ask(vec![one], Way::ForGood);
    until(&mut rig, |v| v.session.question().is_some());
    assert_eq!(rig.state_mut().view.session.answer(true), None);
    // it is looked at within a moment, and what was seen of it counts for a second. When a busy computer is later than that,
    // the copy is gone already
    std::thread::sleep(Duration::from_millis(200));
    std::fs::remove_file(dir.join(other)).unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    until(&mut rig, |v| !v.session.is_busy());
    assert!(!rig.state().asked.iter().any(|a| matches!(a, Action::Delete { .. })), "{:?}", rig.state().asked);
    let said = rig.state().view.message.as_ref().unwrap();
    assert!(said.lines[1].contains("fehlt"), "{:?}", said.lines);
}

/// `X:` ─ Ordner ─ eins.bin 40 GB; zwei.bin, the same; gesperrt; Verweis ─ a junction
fn small() -> Tree {
    let mut b = Builder::new("X:");
    let dir = b.add(0, "Ordner", Kind::Folder, 0);
    b.add(dir, "eins.bin", Kind::File(40 << 30), 1_700_000_000);
    b.add(0, "zwei.bin", Kind::File(40 << 30), 1_600_000_000);
    let locked = b.add(0, "gesperrt", Kind::Folder, 0);
    b.flag(locked, space::tree::DENIED);
    let link = b.add(0, "Verweis", Kind::Folder, 0);
    b.flag(link, space::tree::JUNCTION);
    b.build()
}

fn alike(size: u64, groups: &[&[u32]]) -> Vec<space::dups::Group> {
    groups.iter().map(|&ids| space::dups::Group { size, ids: ids.into() }).collect()
}

fn chosen(rig: &Rig) -> Vec<u32> {
    let mut ids: Vec<u32> = rig.state().view.sel.ids.iter().copied().collect();
    ids.sort_unstable();
    ids
}

#[test]
fn duplicates_are_marked_by_folder() {
    let mut rig = shown(small(), vec2(720.0, 460.0));
    rig.state_mut().view.session.invent_dups(alike(40 << 30, &[&[2, 3]]));
    rig.state_mut().view.tab = Tab::Dups;
    rig.run_steps(3);
    for (entry, ids) in
        [("1 Datei · 40,0 GB", [2]), ("Alle bis auf die älteste", [2]), ("Alle bis auf die neueste", [3])]
    {
        rig.get_by_label("Markieren").click();
        rig.run_steps(3);
        assert!(rig.state().view.spare.is_some());
        rig.get_by_label_contains(entry).click();
        rig.run_steps(4);
        assert_eq!((chosen(&rig), rig.state().view.spare.is_some()), (ids.into(), false), "{entry}");
    }
}

/// The folder that is chosen among the folders is the one that is searched, and one can read that before and after.
#[test]
fn duplicates_are_looked_for_in_the_chosen_folder() {
    let mut rig = shown(small(), vec2(1280.0, 800.0));
    let shows = |rig: &mut Rig, tab, wanted: &str| {
        rig.state_mut().view.tab = tab;
        rig.run_steps(3);
        assert!(rig.query_all_by_label_contains(wanted).next().is_some(), "{wanted}");
    };
    let pick = |rig: &mut Rig, tab, id, m| {
        rig.state_mut().view.tab = tab;
        rig.state_mut().view.todo.push(Do::Pick(id, m));
        rig.run_steps(3);
        rig.state().view.dups_in
    };
    rig.state_mut().view.session.invent_dups(alike(40 << 30, &[&[2, 3]]));
    shows(&mut rig, Tab::Folders, "Duplikate nur hier? Ordner anklicken");
    shows(&mut rig, Tab::Dups, "Alles durchsuchen");
    assert_eq!(pick(&mut rig, Tab::Folders, 1, Modifiers::NONE), 1);
    shows(&mut rig, Tab::Folders, "Duplikate nur in „Ordner“");
    // neither a file of another list nor a look at it changes the folder
    assert_eq!(pick(&mut rig, Tab::Dups, 3, Modifiers::NONE), 1);
    shows(&mut rig, Tab::Dups, "Nur „Ordner“ durchsuchen");
    shows(&mut rig, Tab::Dups, "Überall: 1 Datei, 40,0 GB zu viel");
    // a file, a junction and several entries are no folder to search
    for id in [3, 5] {
        assert_eq!(pick(&mut rig, Tab::Folders, id, Modifiers::NONE), 0);
    }
    pick(&mut rig, Tab::Folders, 1, Modifiers::NONE);
    assert_eq!(pick(&mut rig, Tab::Folders, 4, Modifiers::COMMAND), 0);
    // from the menu of a folder
    let at = row(&rig, "Ordner").left_center() + vec2(60.0, 0.0);
    click(&mut rig, at, egui::PointerButton::Secondary);
    rig.get_by_label_contains("Duplikate in diesem Ordner suchen").click();
    rig.run_steps(2);
    until(&mut rig, |v| v.session.comparing().is_none());
    assert_eq!((rig.state().view.tab, rig.state().view.dups_in), (Tab::Dups, 1));
    shows(&mut rig, Tab::Dups, "In „Ordner“: keine Duplikate gefunden.");
}

#[test]
fn duplicates_are_sorted_by_column() {
    // the big ones bring less, as there are only two of them
    let mut b = Builder::new("X:");
    for (name, size) in [("m", 5), ("z", 5), ("n", 5), ("c", 8), ("b", 8)] {
        b.add(0, name, Kind::File(size), 0);
    }
    let mut rig = shown(b.build(), vec2(1280.0, 800.0));
    let found = || [alike(5, &[&[1, 2, 3]]), alike(8, &[&[4, 5]])].concat();
    rig.state_mut().view.session.invent_dups(found());
    rig.state_mut().view.tab = Tab::Dups;
    rig.run_steps(3);
    let order = |rig: &Rig| rig.state().view.in_front();
    for (col, wanted) in [("Name", [5, 4, 1, 3, 2]), ("Name", [2, 3, 1, 4, 5]), ("Größe", [4, 5, 1, 2, 3])] {
        rig.get_by_role_and_label(Role::ColumnHeader, col).click();
        rig.run_steps(3);
        assert_eq!(order(&rig), wanted, "{col}");
    }
    // what a new search finds comes in the same order
    rig.state_mut().view.session.invent_dups(found());
    rig.run_steps(3);
    assert_eq!(order(&rig), [4, 5, 1, 2, 3]);
}

/// Clicks on the head of a column and says which way it is sorted then.
fn sort_by(rig: &mut Rig, col: &str) -> egui::accesskit::SortDirection {
    rig.get_by_role_and_label(Role::ColumnHeader, col).click();
    rig.run_steps(3);
    until(rig, |v| v.tab != Tab::Files || v.files.rx.is_none() && !v.files.stale);
    let sorted: Vec<_> = rig
        .get_all_by_role(Role::ColumnHeader)
        .filter_map(|n| Some((n.accesskit_node().label()?, n.accesskit_node().data().sort_direction()?)))
        .collect();
    // the types beside the list have a head of their own
    sorted.into_iter().find(|s| s.0 == col).unwrap_or_else(|| panic!("no arrow at {col}")).1
}

/// `X:` ─ Beta ─ c.txt 25; alpha ─ (tief ─ a.bin 10), b.txt 20; d.log 5
fn folders() -> Tree {
    let mut b = Builder::new("X:");
    let beta = b.add(0, "Beta", Kind::Folder, 0);
    let alpha = b.add(0, "alpha", Kind::Folder, 0);
    let deep = b.add(alpha, "tief", Kind::Folder, 0);
    for (dir, name, size) in [(beta, "c.txt", 25), (alpha, "b.txt", 20), (deep, "a.bin", 10), (0, "d.log", 5)] {
        b.add(dir, name, Kind::File(size), 0);
    }
    b.build()
}

#[test]
fn every_column_can_be_sorted_by() {
    use egui::accesskit::SortDirection::{Ascending, Descending};
    let mut rig = shown(folders(), vec2(1280.0, 800.0));
    rig.state_mut().view.settings.types = false;
    rig.run_steps(2);
    let names = |rig: &Rig, ids: Vec<u32>| {
        let tree = rig.state().view.session.tree().unwrap().clone();
        ids.into_iter().map(|i| tree.name(i).into_owned()).collect::<Vec<_>>().join(" ")
    };
    let front = |rig: &Rig| names(rig, rig.state().view.in_front());
    // all there are have a name, a role and an answer to a click
    for (tab, cols) in [
        (Tab::Folders, &["Name", "Anteil", "Belegt", "Dateien", "Geändert", "Größe", "Ordner"][..]),
        (Tab::Files, &["Name", "Ordner", "Belegt", "Geändert", "Größe"]),
    ] {
        rig.state_mut().view.tab = tab;
        rig.run_steps(3);
        assert_eq!(rig.get_all_by_role(Role::ColumnHeader).count(), cols.len());
        for col in cols {
            let first = sort_by(&mut rig, col);
            assert_ne!(sort_by(&mut rig, col), first, "{tab:?}, {col}");
        }
    }
    // folders as in a path, not by the folder at its end; what was chosen stays so
    let file = rig.state().view.files.hits.ids[1];
    rig.state_mut().view.pick(file, Modifiers::NONE);
    for (direction, wanted) in [(Ascending, "d.log b.txt a.bin c.txt"), (Descending, "c.txt a.bin b.txt d.log")] {
        assert_eq!((sort_by(&mut rig, "Ordner"), front(&rig)), (direction, wanted.into()));
        assert_eq!(chosen(&rig), [file]);
    }
    let ids = rig.state().view.files.hits.ids.clone();
    let [c, a, b, d] = ids[..] else { panic!() };
    rig.state_mut().view.session.invent_dups(alike(9, &[&[b, c], &[a, d]]));
    rig.state_mut().view.tab = Tab::Dups;
    rig.run_steps(3);
    for (direction, wanted) in [(Ascending, "d.log a.bin b.txt c.txt"), (Descending, "c.txt b.txt a.bin d.log")] {
        assert_eq!((sort_by(&mut rig, "Ordner"), front(&rig)), (direction, wanted.into()));
    }
    // what a new search finds as well, until another column is clicked
    rig.state_mut().view.session.invent_dups(alike(9, &[&[a, b], &[c, d]]));
    rig.run_steps(3);
    assert_eq!(front(&rig), "c.txt d.log a.bin b.txt");
    assert_eq!((sort_by(&mut rig, "Name"), front(&rig)), (Ascending, "a.bin b.txt c.txt d.log".into()));

    rig.state_mut().view.tab = Tab::Folders;
    rig.state_mut().view.open.extend(0..4);
    rig.state_mut().view.rows_stale = true;
    rig.run_steps(3);
    // the largest share of each folder, whatever takes up more elsewhere
    assert_eq!(
        (sort_by(&mut rig, "Anteil"), front(&rig)),
        (Descending, "X: alpha b.txt tief a.bin Beta c.txt d.log".into())
    );
}

#[test]
fn types_can_be_sorted() {
    let mut rig = shown(folders(), vec2(1600.0, 800.0));
    rig.state_mut().view.tab = Tab::Files;
    rig.run_steps(2);
    // room for the last column as well
    rig.state_mut().view.widths.insert("types", vec![0.0, 50.0, 60.0, 50.0]);
    rig.run_steps(2);
    let colors = rig.state().view.colors.clone();
    let types = |rig: &Rig| {
        let view = &rig.state().view;
        let tree = view.session.tree().unwrap();
        view.types.iter().map(|&e| &*tree.exts[e as usize].name).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(types(&rig), ".txt .bin .log");
    // "Typ" is only there, the others come first in the list on the left
    let head = |rig: &Rig, col: &str| {
        let mut all = rig.get_all_by_role_and_label(Role::ColumnHeader, col).map(|n| n.rect().center());
        let first = all.next().unwrap();
        all.fold(first, |a, b| if b.x > a.x { b } else { a })
    };
    for (col, wanted) in [
        ("Typ", ".bin .log .txt"),
        ("Typ", ".txt .log .bin"),
        ("Belegt", ".txt .bin .log"),
        ("Belegt", ".log .bin .txt"),
        ("Dateien", ".txt .bin .log"),
        ("Anteil", ".txt .bin .log"),
        ("Anteil", ".log .bin .txt"),
    ] {
        let at = head(&rig, col);
        click(&mut rig, at, egui::PointerButton::Primary);
        assert_eq!(types(&rig), wanted, "{col}");
    }
    assert_eq!(rig.state().view.colors, colors);
}

/// WCAG 2.4.7 and 1.4.11.
#[test]
fn the_head_shows_where_the_keyboard_is() {
    let mut rig = shown(folders(), vec2(1000.0, 700.0));
    let accent = egui_look::pal_of(rig.ctx.theme()).accent;
    let head = rig.get_by_role_and_label(Role::ColumnHeader, "Geändert").rect();
    let ring = |rig: &Rig| {
        rig.output().shapes.iter().any(|s| match &s.shape {
            egui::Shape::Rect(r) => {
                r.rect.contains_rect(head.shrink(1.0)) && r.stroke == egui::Stroke::new(2.0, accent)
            }
            _ => false,
        })
    };
    assert!(!ring(&rig));
    rig.get_by_role_and_label(Role::ColumnHeader, "Geändert").focus();
    rig.run_steps(2);
    assert!(ring(&rig));
    key(&mut rig, Modifiers::NONE, Key::Enter);
    assert_eq!(rig.state().view.sorted.key, Column::By(By::Time));
}

/// The rows may be others then. What is no longer in the list is not chosen any more, and the keys go on from there.
#[test]
fn the_keys_stay_in_the_list_when_a_search_ends() {
    for (what, start, found, chosen_then, below) in [
        ("one group more", 3, &[&[5, 6][..], &[3, 4], &[1, 2]][..], &[1, 3, 5][..], 4),
        ("one group less", 3, &[&[1, 2]], &[1], 2),
        ("another group in its place", 2, &[&[3, 4], &[5, 6]], &[5], 3),
    ] {
        let mut b = Builder::new("X:");
        for name in ["a", "b", "c", "d", "e", "f"] {
            b.add(0, name, Kind::File(9), 0);
        }
        let mut rig = shown(b.build(), vec2(1280.0, 800.0));
        rig.state_mut().view.session.invent_dups(alike(9, &[&[1, 2], &[3, 4]]));
        rig.state_mut().view.tab = Tab::Dups;
        rig.run_steps(3);
        key(&mut rig, Modifiers::NONE, Key::Home);
        rig.state_mut().view.pick(start, Modifiers::NONE);
        rig.state_mut().view.sel.ids.extend([1, 5]);
        rig.state_mut().view.session.invent_dups(alike(9, found));
        rig.run_steps(3);
        assert_eq!(chosen(&rig), chosen_then, "{what}");
        let (list, rows) = (rig.state().view.list, rig.state().view.in_front());
        assert_eq!(rig.ctx.memory(|m| m.focused()), list, "{what}");
        key(&mut rig, Modifiers::NONE, Key::ArrowDown);
        assert_eq!(rig.state().view.sel.cur, below, "{what}: {rows:?}");
    }
}

/// By keyboard: to the recycle bin, and back to where it was.
#[test]
fn what_went_to_the_bin_comes_back() {
    let mut rig = shown(small(), vec2(1000.0, 700.0));
    assert!(rig.query_by_label_contains("Rückgängig").is_none());
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let wait = std::sync::Mutex::new(wait);
    rig.state_mut().view.session.restore = Some(Arc::new(move |paths| {
        wait.lock().unwrap().recv().unwrap();
        paths.iter().map(|p| if p.ends_with("zwei.bin") { Err("Nicht mehr da.".into()) } else { Ok(()) }).collect()
    }));
    rig.run_steps(2);
    let undo = |rig: &Rig| !rig.get_by_label_contains("Rückgängig").accesskit_node().is_disabled();
    assert!(!undo(&rig));
    rig.state_mut().view.pick(1, Modifiers::NONE);
    rig.state_mut().view.pick(3, Modifiers::COMMAND);
    key(&mut rig, Modifiers::NONE, Key::Delete);
    until(&mut rig, |v| v.session.question().is_some());
    rig.state_mut().view.todo.push(Do::Answer(true));
    rig.run_steps(2);
    let gone = ["X:/Ordner", "X:/zwei.bin"].map(|path| Outcome { path: path.into(), left: Left::Nothing, why: None });
    rig.state_mut().view.session.deleted(gone.into());
    until(&mut rig, |v| !v.session.is_busy());
    assert!(undo(&rig) && rig.state().view.rows.len() == 3);
    key(&mut rig, Modifiers::COMMAND, Key::Z);
    rig.get_by_label("Wird aus dem Papierkorb zurückgeholt …");
    assert!(!undo(&rig));
    go.send(()).unwrap();
    until(&mut rig, |v| v.message.is_some());
    let view = &rig.state().view;
    assert_eq!((chosen(&rig), view.rows.len(), &*view.note), (vec![1], 4, "Ordner ist wieder da."));
    rig.get_by_label_contains("Nicht alles ließ sich zurückholen");
    rig.get_by_label("Nicht mehr da.");
}

#[test]
fn a_locked_folder_is_explained() {
    let mut rig = shown(small(), vec2(1280.0, 800.0));
    rig.ctx.all_styles_mut(|s| {
        (s.interaction.tooltip_delay, s.interaction.show_tooltips_only_when_still) = (0.0, false);
    });
    rig.get_by_label("1 Ordner nicht lesbar");
    let (sign, _) =
        texts(&rig).into_iter().filter(|t| t.0 == egui_look::icon::LOCK_SIMPLE).map(|t| (t.1, ())).next().unwrap();
    for (at, there) in [(sign + vec2(-4.0, 6.0), true), (sign + vec2(200.0, 6.0), false)] {
        rig.hover_at(at);
        rig.run_steps(4);
        assert_eq!(texts(&rig).iter().any(|t| t.0.starts_with("Nicht lesbar: ")), there);
    }
}

#[test]
fn signs_lead_to_the_program() {
    let mut rig = shown(sample(), vec2(1000.0, 700.0));
    let mark = Mark { path: PathBuf::from("X:").join("gross"), text: "Kann weg".into(), bytes: 5 << 20, id: 42 };
    rig.state_mut().view.session.set_marks(vec![mark]);
    rig.run_steps(2);
    rig.get_by_role_and_label(Role::Button, "Kann weg, 5,0 MB").click();
    rig.run_steps(3);
    assert_eq!(std::mem::take(&mut rig.state_mut().asked), [Action::Mark(42)]);
    // the folder above it says so as well, as long as it is closed
    let deep = Mark { path: PathBuf::from("X:/gross/tief"), text: "Kann weg".into(), bytes: 3 << 20, id: 43 };
    rig.state_mut().view.session.set_marks(vec![deep]);
    rig.run_steps(2);
    let says = |rig: &Rig| {
        rig.get_all_by_role(Role::Row)
            .any(|n| n.accesskit_node().label().is_some_and(|l| l.contains("Darin: Kann weg, 3,0 MB")))
    };
    assert!(says(&rig));
    for k in [Key::ArrowDown, Key::ArrowRight] {
        key(&mut rig, Modifiers::NONE, k);
    }
    assert!(!says(&rig));
    let mark = Mark { path: PathBuf::from("X:").join("gross"), text: "Kann weg".into(), bytes: 5 << 20, id: 42 };
    rig.state_mut().view.session.set_marks(vec![mark]);
    rig.run_steps(2);
    // and by way of the menu
    let at = row(&rig, "gross").left_center() + vec2(60.0, 0.0);
    click(&mut rig, at, egui::PointerButton::Secondary);
    assert_eq!(rig.state().view.sel.sum.0, 1, "a right click chooses");
    rig.get_by_label_contains("Kann weg: 5,0 MB").click();
    rig.run_steps(3);
    assert_eq!(rig.state().asked, [Action::Mark(42)]);
}

/// Everything in the menu of a row without a mouse: also the sign of the program, and what the page has no button for.
#[test]
fn the_menu_opens_with_the_keyboard() {
    let mut rig = shown(sample(), vec2(1000.0, 700.0));
    let mark = Mark { path: PathBuf::from("X:").join("gross"), text: "Kann weg".into(), bytes: 5 << 20, id: 42 };
    rig.state_mut().view.session.set_marks(vec![mark]);
    key(&mut rig, Modifiers::NONE, Key::ArrowDown);
    for (m, k) in [(Modifiers::NONE, Key::Menu), (Modifiers::SHIFT, Key::F10)] {
        key(&mut rig, m, k);
        let (menu, row) = (rig.get_by_label_contains("Kann weg: 5,0 MB").rect(), row(&rig, "gross"));
        assert!(menu.top() >= row.bottom() - 1.0 && menu.top() < row.bottom() + 40.0, "{menu:?} at {row:?}");
        key(&mut rig, Modifiers::NONE, Key::ArrowDown);
        key(&mut rig, Modifiers::NONE, Key::Enter);
        assert!(!egui::Popup::is_any_open(&rig.ctx));
        assert_eq!(std::mem::take(&mut rig.state_mut().asked), [Action::Mark(42)], "{k:?}");
    }
    // closed again, the keys are for the list as before; at the lower edge the menu still fits
    key(&mut rig, Modifiers::NONE, Key::End);
    key(&mut rig, Modifiers::NONE, Key::Menu);
    let last = rig.get_all_by_label_contains("Pfad kopieren").map(|n| n.rect().bottom()).fold(0.0, f32::max);
    assert!(egui::Popup::is_any_open(&rig.ctx) && last < 700.0, "{last}");
    key(&mut rig, Modifiers::NONE, Key::Escape);
    key(&mut rig, Modifiers::NONE, Key::Home);
    assert_eq!(rig.state().view.sel.cur, 0);
}

/// Everything a view can delete must be seen in the list in front.
#[test]
fn what_is_not_in_the_list_is_not_chosen() {
    let mut rig = shown(sample(), vec2(1000.0, 700.0));
    rig.state_mut().view.settings.ask_bin = false;
    let nothing = |rig: &mut Rig, when: &str| {
        for m in [Modifiers::NONE, Modifiers::SHIFT] {
            key(rig, m, Key::Delete);
            std::thread::sleep(Duration::from_millis(30));
            rig.run_steps(3);
        }
        let view = &rig.state().view;
        assert!(view.session.question().is_none() && rig.state().asked.is_empty(), "{when}");
        assert!(rig.query_all_by_label_contains("in den Papierkorb").next().is_none(), "{when}");
    };
    // the folder is in no list of files
    key(&mut rig, Modifiers::NONE, Key::ArrowDown);
    rig.get_by_role_and_label(Role::Tab, "Dateien").click();
    rig.run_steps(3);
    nothing(&mut rig, "another tab");
    until(&mut rig, |v| v.files.rx.is_none() && v.files.hits.found == 43);
    // a.bin is, until the search is for something else
    rig.ctx.memory_mut(|m| m.stop_text_input());
    key(&mut rig, Modifiers::NONE, Key::ArrowDown);
    assert_eq!(rig.state().view.sel.sum.0, 1);
    key(&mut rig, Modifiers::COMMAND, Key::F);
    rig.event(egui::Event::Text("text".into()));
    rig.run_steps(1);
    until(&mut rig, |v| v.files.rx.is_none() && v.files.hits.found == 1);
    rig.ctx.memory_mut(|m| m.stop_text_input());
    nothing(&mut rig, "another search");
    // what lies in a folder that is closed
    let file = rig.state().view.session.tree().unwrap().find(&["X:/gross/a.bin".into()])[0].unwrap();
    rig.state_mut().view.todo.push(Do::Show(file));
    rig.run_steps(2);
    assert_eq!(rig.state().view.sel.sum.0, 1);
    rig.state_mut().view.todo.push(Do::Toggle(1));
    rig.run_steps(2);
    nothing(&mut rig, "a closed folder");
}

/// Another program would only ask when it is told to. What a cloud loses is always asked.
#[test]
fn a_cloud_is_asked_about_and_named() {
    let mut b = Builder::new("X:");
    let cloud = b.add(0, "OneDrive", Kind::Folder, 0);
    let film = b.add(cloud, "Hochzeit.mp4", Kind::File(4 << 30), 0);
    b.flag(film, space::tree::CLOUD);
    let mut rig = shown(b.build(), vec2(1000.0, 700.0));
    rig.state_mut().view.settings.ask_bin = false;
    key(&mut rig, Modifiers::NONE, Key::ArrowDown);
    key(&mut rig, Modifiers::NONE, Key::Delete);
    until(&mut rig, |v| v.session.question().is_some());
    rig.get_by_label_contains("Verschwindet auch in der Cloud und auf anderen Geräten: 1");
    assert!(rig.state().asked.is_empty());
}

/// The list of types is a stop for the Tab key like the others, so its keys must do something and be seen.
#[test]
fn types_by_keyboard() {
    let mut rig = shown(sample(), vec2(1280.0, 800.0));
    let types = rig.state().view.type_list;
    for _ in 0..40 {
        if rig.ctx.memory(|m| m.focused()) == types {
            break;
        }
        key(&mut rig, Modifiers::NONE, Key::Tab);
    }
    assert_eq!(rig.ctx.memory(|m| m.focused()), types);
    let name =
        |rig: &Rig, e: Option<u32>| e.map(|e| rig.state().view.session.tree().unwrap().exts[e as usize].name.clone());
    let at = |rig: &Rig| {
        let list = rig.get_by_role_and_label(Role::Grid, "Dateitypen");
        list.accesskit_node().active_descendant().and_then(|row| row.label()).unwrap()
    };
    assert!(at(&rig).starts_with(".bin"), "{}", at(&rig));
    key(&mut rig, Modifiers::NONE, Key::ArrowDown);
    assert!(at(&rig).starts_with(".txt"), "{}", at(&rig));
    key(&mut rig, Modifiers::NONE, Key::Space);
    assert_eq!(name(&rig, rig.state().view.only).as_deref(), Some(".txt"));
    key(&mut rig, Modifiers::NONE, Key::Space);
    assert_eq!(rig.state().view.only, None);
    key(&mut rig, Modifiers::NONE, Key::Menu);
    rig.get_by_label_contains("Auf der Karte hervorheben");
    key(&mut rig, Modifiers::NONE, Key::Escape);
    assert_eq!(rig.ctx.memory(|m| m.focused()), types);
    until(&mut rig, |v| v.tiles.rx.is_none());
    // a click highlights, and the keys stay with the list that was used before
    rig.state_mut().view.todo.push(Do::Show(1));
    rig.run_steps(2);
    let main = row(&rig, "gross").left_center() + vec2(80.0, 0.0);
    click(&mut rig, main, egui::PointerButton::Primary);
    let bin = row(&rig, ".bin").center();
    click(&mut rig, bin, egui::PointerButton::Primary);
    assert_eq!(name(&rig, rig.state().view.only).as_deref(), Some(".bin"));
    let before = rig.state().view.sel.cur;
    key(&mut rig, Modifiers::NONE, Key::ArrowDown);
    assert!(rig.state().view.sel.cur != before);
    // Enter lists the files
    rig.state_mut().view.type_cur = rig.state().view.types[1];
    rig.ctx.memory_mut(|m| m.request_focus(types.unwrap()));
    rig.run_steps(1);
    key(&mut rig, Modifiers::NONE, Key::Enter);
    until(&mut rig, |v| v.tab == Tab::Files && v.files.hits.found == 1);
}

/// The lines between the list, the map and the types are stops for the Tab key as well.
#[test]
fn the_line_between_two_parts_shows_the_keyboard() {
    let mut rig = shown(sample(), vec2(1280.0, 800.0));
    let line = egui::Stroke::new(2.0, egui_look::pal_of(rig.ctx.theme()).accent);
    let lines: Vec<Rect> = rig.get_all_by_role(Role::Splitter).map(|line| line.rect()).collect();
    assert_eq!(lines.len(), 2);
    // egui calls each of them "Resize panel"
    for name in ["Größe der Kachelkarte", "Breite der Dateitypen"] {
        rig.get_by_role_and_label(Role::Splitter, name);
    }
    for (at, place) in lines.into_iter().enumerate() {
        let marked = |rig: &Rig| {
            let on = |shape: &egui::Shape| matches!(shape, egui::Shape::LineSegment { points, stroke } if *stroke == line && points.iter().all(|p| place.expand(1.0).contains(*p)));
            rig.output().shapes.iter().any(|s| on(&s.shape))
        };
        assert!(!marked(&rig));
        rig.get_all_by_role(Role::Splitter).nth(at).unwrap().focus();
        rig.run_steps(2);
        assert!(marked(&rig), "{place:?}");
    }
}

/// One file after the other can go without searching for the place again, and the colours stay with their types.
#[test]
fn after_deleting_the_keys_go_on_where_they_were() {
    let mut rig = shown(sample(), vec2(1280.0, 800.0));
    rig.state_mut().view.tab = Tab::Files;
    until(&mut rig, |v| v.files.hits.found == 43);
    let tree = rig.state().view.session.tree().unwrap().clone();
    let (ids, paths) = (rig.state().view.files.hits.ids.clone(), |id| tree.path_of(id));
    let color_of = |rig: &Rig, id: u32| rig.state().view.colors[tree.node(id).ext as usize];
    let before = [ids[2], ids[9]].map(|id| color_of(&rig, id));
    // the two largest are all there is of their type
    rig.state_mut().view.choose([ids[0], ids[1], ids[8]]);
    rig.state_mut().view.sel.cur = ids[8];
    key(&mut rig, Modifiers::SHIFT, Key::Delete);
    until(&mut rig, |v| v.session.question().is_some());
    rig.state_mut().view.todo.push(Do::Answer(true));
    rig.run_steps(2);
    let gone = [0, 1, 8].map(|i| Outcome { path: paths(ids[i]), left: Left::Nothing, why: None });
    rig.state_mut().view.session.deleted(gone.into());
    until(&mut rig, |v| !v.session.is_busy() && v.files.hits.found == 40);
    assert_eq!([ids[2], ids[9]].map(|id| color_of(&rig, id)), before);
    key(&mut rig, Modifiers::NONE, Key::ArrowDown);
    assert_eq!(rig.state().view.sel.cur, ids[9]);
}

/// A switch that does nothing in this window says why.
#[test]
fn switches_that_need_room() {
    let mut rig = shown(sample(), vec2(760.0, 700.0));
    rig.get_by_label("Ansicht").click();
    rig.run_steps(4);
    let types = rig.get_by_label("Dateitypen, braucht ein größeres Fenster");
    assert!(types.accesskit_node().is_disabled());
    rig.get_by_label("Kachelkarte");
}

/// A program with a menu bar puts the same things there.
#[test]
fn the_menus_of_the_program() {
    let ctx = Context::default();
    let mut view = View::new(&ctx, Arc::new(nothing_stays));
    view.session.invent(Vec::new(), sample(), Duration::ZERO);
    view.go_to(&PathBuf::from("X:").join("gross"));
    let draw = |ui: &mut Ui, view: &mut View| {
        egui_look::menu_bar(ui, |ui| {
            egui_look::menu_button(ui, "Bearbeiten", |ui| view.edit(ui));
            egui_look::menu_button(ui, "Schalter", |ui| view.options(ui));
        });
        view.show(ui);
    };
    let mut rig = Harness::builder()
        .with_size(vec2(900.0, 700.0))
        .with_context_setup(|ctx| egui_look::set_up(ctx, Density::Normal))
        .build_ui_state(draw, view);
    rig.run_steps(3);
    let mut press = |menu: &str, entry: &str| {
        for name in [menu, entry] {
            rig.get_by_label_contains(name).click();
            rig.run_steps(4);
        }
    };
    press("Bearbeiten", "Auf der Karte vergrößern");
    press("Schalter", "Freier Speicher");
    let view = rig.state();
    assert!(view.tiles.root == view.sel.cur && view.tiles.root != 0 && view.settings.free);
}

/// What the page says aloud, and that the keys are heard in one list.
#[test]
fn everything_has_a_name() {
    let mut rig = shown(sample(), vec2(1000.0, 700.0));
    key(&mut rig, Modifiers::NONE, Key::ArrowDown);
    let list = rig.get_by_role_and_label(Role::Grid, "Ordner");
    let at = list.accesskit_node().active_descendant().unwrap();
    assert_eq!(at.label().as_deref(), Some("gross, 90,0 MB, 90,0 %, Ordner, 2 Dateien"));
    assert_eq!((at.is_selected(), at.is_focused()), (Some(true), true));
    for name in ["Neu einlesen (F5)", "Ansicht", "Dateien suchen", "Öffnen", "Pfad kopieren (Strg+C)"] {
        rig.get_all_by_label(name).next().unwrap();
    }
    // Tab leaves the list instead of going through its rows
    key(&mut rig, Modifiers::NONE, Key::Tab);
    let list = rig.state().view.list;
    assert!(rig.ctx.memory(|m| m.focused()) != list);
    // whoever is on a button does not mean the list
    key(&mut rig, Modifiers::NONE, Key::Delete);
    assert!(!rig.state().view.session.is_waiting() && rig.state().view.session.question().is_none());
}

/// Another part of the program has a question open.
#[test]
fn keys_belong_to_a_window_in_front() {
    let ctx = Context::default();
    let mut view = View::new(&ctx, Arc::new(nothing_stays));
    view.session.invent(Vec::new(), sample(), Duration::ZERO);
    view.session.read("X:".as_ref());
    let mut rig = Harness::builder().with_context_setup(|ctx| egui_look::set_up(ctx, Density::Normal)).build_ui_state(
        |ui, view: &mut View| {
            view.show(ui);
            egui_look::dialog(ui.ctx(), "Frage", 200.0, |_| {});
        },
        view,
    );
    rig.run_steps(3);
    let before = rig.state().sel.cur;
    for k in [Key::ArrowDown, Key::Delete, Key::End] {
        rig.key_press(k);
        rig.run_steps(2);
    }
    assert!(rig.state().sel.cur == before && rig.state().sel.ids.is_empty());
}

#[test]
fn the_map_shows_the_file_under_the_mouse() {
    let mut rig = shown(sample(), vec2(1000.0, 700.0));
    let map = rig.get_by_role(Role::Image).rect();
    // the largest file is at the left
    click(&mut rig, map.left_center() + vec2(40.0, 0.0), egui::PointerButton::Primary);
    let view = &rig.state().view;
    let tree = view.session.tree().unwrap();
    assert_eq!((tree.name(view.sel.cur), view.rows.len()), ("a.bin".into(), 45));
    // its menu stays while the mouse goes into it
    let at = map.center();
    click(&mut rig, at, egui::PointerButton::Secondary);
    for by in 1..5 {
        rig.hover_at(at + vec2(8.0, 8.0) * by as f32);
        rig.run_steps(1);
        assert!(egui::Popup::is_any_open(&rig.ctx), "{by}");
    }
    key(&mut rig, Modifiers::NONE, Key::Escape);
    // without the folder it was in, it is another picture
    let id = rig.state().view.session.tree().unwrap().find(&["X:/gross/tief".into()])[0].unwrap();
    rig.state_mut().view.todo.push(Do::Zoom(id));
    rig.run_steps(1);
    until(&mut rig, |v| v.tiles.shown.root == id);
    key(&mut rig, Modifiers::NONE, Key::Backspace);
    until(&mut rig, |v| v.tiles.shown.root != id);
}

/// Every text with where it ends.
fn texts(rig: &Rig) -> Vec<(String, egui::Pos2)> {
    let text = |s: &egui::epaint::ClippedShape| match &s.shape {
        egui::Shape::Text(t) => {
            let shown = t.galley.rows.iter().flat_map(|r| r.glyphs.iter().map(|g| g.chr)).collect();
            Some((shown, t.visual_bounding_rect().intersect(s.clip_rect).max))
        }
        _ => None,
    };
    rig.output().shapes.iter().filter_map(text).collect()
}

#[test]
fn a_long_path_leaves_room_for_the_rest() {
    let long = |i: u32| format!("{i} ein Ordner mit langem Namen");
    for size in [vec2(700.0, 460.0), vec2(1280.0, 820.0)] {
        let mut b = Builder::new(format!("X:{}", "/abcdefghi".repeat(19)));
        let deep = (0..9).fold(0, |at, i| b.add(at, &long(i), Kind::Folder, 0));
        b.add(deep, "a.bin", Kind::File(5000), 0);
        let tree = b.build();
        let mut rig = shown(tree, size);
        for (root, name) in [(0, "X:/"), (deep, "8 ein Ordner")] {
            rig.state_mut().view.todo.extend([Do::Zoom(root), Do::Show(deep)]);
            rig.run_steps(1);
            until(&mut rig, |v| v.tiles.shown.root == root);
            let all = texts(&rig);
            for start in ["4,9 KB · 1 Datei", name, "4,9 KB in den Papierkorb"] {
                let ends = all.iter().filter(|t| t.0.starts_with(start)).map(|t| t.1.x).fold(0.0, f32::max);
                assert!((1.0..size.x).contains(&ends), "{start} at {ends} of {}", size.x);
            }
        }
    }
}

/// Of what cannot be undone the names must be seen, and the buttons too.
#[test]
fn the_question_shows_all_names_and_its_buttons() {
    let mut b = Builder::new(format!("X:{}", "/Ein ziemlich langer Ordnername".repeat(12)));
    let names = ["Rechnung.pdf".to_string(), "Urlaub 2026.jpg".into(), format!("{}Ende.txt", "Ein Name ".repeat(24))];
    let go = names.clone().map(|name| b.add(0, &name, Kind::File(5), 0));
    let stay: Vec<u32> = (0..7).map(|i| b.add(0, &format!("Bleibt {i}"), Kind::File(5), 0)).collect();
    let tree = b.build();
    let path = tree.path.clone();
    let stays = |tree: &Tree, ids: &[u32]| -> Vec<Option<String>> {
        ids.iter().map(|&i| tree.name(i).starts_with("Bleibt").then(|| "Gebraucht.".into())).collect()
    };
    let size = vec2(720.0, 460.0);
    let mut rig = rig(size, Arc::new(stays), |view| {
        view.session.invent(Vec::new(), tree, Duration::ZERO);
        view.session.read(&path);
    });
    let mut ask = |ids: Vec<u32>| {
        rig.state_mut().view.session.ask(ids, Way::ForGood);
        until(&mut rig, |v| v.session.question().is_some());
        let all = texts(&rig);
        rig.state_mut().view.session.answer(false);
        rig.run_steps(2);
        all
    };
    let all = ask(go.to_vec());
    for name in &names {
        let row = all.iter().find(|t| t.0.starts_with('…') && t.0.ends_with(&**name));
        assert!(row.is_some_and(|t| t.1.x < 610.0), "{name}: {all:?}");
    }
    let all = ask(go.into_iter().chain(stay).collect());
    for shown in ["Bleibt 0. G", "Bleibt 4. G", "und weitere: 2", "Abbrechen"] {
        assert!(all.iter().any(|t| t.0.contains(shown) && t.1.y < size.y - 10.0), "{shown}: {all:?}");
    }
}

/// With administrator rights to ask for, a drive is for the program first.
#[test]
fn drives_that_want_administrator_rights() {
    let drive = space::scan::Drive {
        path: "X:".into(),
        label: "Archiv".into(),
        system: "NTFS".into(),
        total: 100,
        free: 40,
        local: true,
    };
    let mut rig = rig(vec2(800.0, 500.0), Arc::new(nothing_stays), |view| {
        view.session.invent(vec![drive], sample(), Duration::ZERO);
        view.session.offers.elevate_first = true;
    });
    rig.get_by_role_and_label(Role::Button, "Archiv (X:), 40 B frei von 100 B").click();
    rig.run_steps(3);
    let ask = cfg!(windows) && !space::scan::is_admin();
    assert_eq!(rig.state().asked, if ask { vec![Action::Elevate("X:".into())] } else { vec![] });
    assert_eq!(rig.state().view.session.tree().is_some(), !ask);
}

/// What could not be read is a link where administrator rights help, and a label everywhere else.
#[test]
fn a_click_on_what_was_not_readable_asks_for_rights() {
    for offered in [false, true] {
        let mut rig = shown(small(), vec2(900.0, 500.0));
        rig.state_mut().view.session.offers.elevate = offered;
        rig.run_steps(2);
        let could = rig.state().view.session.could_elevate();
        assert_eq!(could, offered && !space::scan::is_admin());
        let Some(link) = rig.query_by_role_and_label(Role::Link, "1 Ordner nicht lesbar") else {
            assert!(!could);
            continue;
        };
        link.click();
        rig.run_steps(2);
        assert_eq!(rig.state().asked, [Action::Elevate("X:".into())]);
    }
}

/// While the system asks, the page says what it waits for. After a no the tree is there as before.
#[test]
fn waiting_for_administrator_rights() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("x"), "x").unwrap();
    let (answer, answers) = std::sync::mpsc::channel::<()>();
    let answers = std::sync::Mutex::new(answers);
    let mut rig = rig(vec2(900.0, 500.0), Arc::new(nothing_stays), |view| {
        view.session.elevated = Some(Arc::new(move |_, _, _| {
            answers.lock().unwrap().recv().unwrap();
            None
        }));
        view.session.read(dir.path());
    });
    until(&mut rig, |v| v.session.tree().is_some() && !v.session.is_busy());
    rig.state_mut().view.session.read_elevated(dir.path());
    rig.run_steps(2);
    rig.get_by_label("Wartet auf die Administratorrechte …");
    answer.send(()).unwrap();
    until(&mut rig, |v| !v.session.is_busy());
    assert!(rig.query_by_label("Wartet auf die Administratorrechte …").is_none());
    assert!(rig.state().view.session.tree().is_some() && rig.state().view.message.is_none());
}

/// Opening and closing makes only a few rows. They must be the same as if all were made.
#[test]
fn rows_after_opening_and_closing() {
    let mut rig = shown(sample(), vec2(1000.0, 700.0));
    let view = &mut rig.state_mut().view;
    let tree = view.session.tree().unwrap().clone();
    let ids = tree.find(&["X:/gross/tief/b.bin".into(), "X:/gross".into(), "X:/gross/tief".into(), "X:/".into()]);
    let [file, big, deep, top] = ids.into_iter().flatten().collect::<Vec<_>>()[..] else { panic!() };
    let mut counts = Vec::new();
    for order in [Order::default(), Order { by: space::search::By::Name, up: true }] {
        (view.sorted, view.rows_stale) = (order.into(), true);
        view.make_rows();
        for act in
            [Do::Show(file), Do::Toggle(big), Do::Toggle(deep), Do::Toggle(big), Do::Toggle(top), Do::Toggle(top)]
        {
            view.one(act);
            assert_eq!(view.rows, view.rows_of(&tree, tree.root, 0));
            counts.push(view.rows.len());
        }
        view.one(Do::Toggle(big));
    }
    assert_eq!(counts, [46, 43, 43, 45, 1, 45, 46, 43, 43, 45, 1, 45]);
}

/// When the next picture is due.
fn pause(rig: &Rig) -> Duration {
    rig.output().viewport_output.values().map(|v| v.repaint_delay).min().unwrap()
}

/// Every sign of something going on has a name, and none asks for more pictures than it needs.
#[test]
fn what_goes_on_is_named_and_drawn_calmly() {
    let calm = |rig: &mut Rig, name: &str| {
        let listing = rig.state().view.session.is_listing();
        // another thread may ask for a picture in between
        let calm = (0..20).any(|_| {
            rig.run_steps(3);
            (Duration::from_millis(90)..=Duration::from_millis(110)).contains(&pause(rig))
        });
        if listing && !rig.state().view.session.is_listing() {
            return; // the drives have answered meanwhile
        }
        assert!(calm, "{name}: {:?}", pause(rig));
        let sign = rig.get_by_role(Role::ProgressIndicator);
        assert!(sign.accesskit_node().label().is_some_and(|l| l.contains(name)), "{name}: {sign:?}");
    };
    // the drives still have to answer; nothing is read when the test ends before that
    let mut rig = rig(vec2(800.0, 500.0), Arc::new(nothing_stays), |view| view.session.load_drives());
    if rig.state().view.session.drives.is_empty() && rig.state().view.session.is_listing() {
        calm(&mut rig, "Laufwerke werden gesucht");
    }
    let mut rig = shown(small(), vec2(1000.0, 700.0));
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let wait = std::sync::Mutex::new(wait);
    rig.state_mut().view.session.restore = Some(Arc::new(move |paths| {
        _ = wait.lock().unwrap().recv();
        vec![Ok(()); paths.len()]
    }));
    rig.state_mut().view.session.ask(vec![3], Way::Bin);
    until(&mut rig, |v| v.session.question().is_some());
    rig.state_mut().view.session.answer(true);
    calm(&mut rig, "In den Papierkorb: 0 von 1");
    let gone = Outcome { path: "X:/zwei.bin".into(), left: Left::Nothing, why: None };
    rig.state_mut().view.session.deleted(vec![gone]);
    until(&mut rig, |v| !v.session.is_busy());
    rig.state_mut().view.session.undo();
    calm(&mut rig, "Wird aus dem Papierkorb zurückgeholt");
    drop(go);
}

/// A new line in a name would turn one file of the question into two, and a sign for the direction of writing hides what
/// kind of file it is.
#[test]
fn names_cannot_deceive() {
    let mut b = Builder::new("X:");
    let dir = b.add(0, "Ordner\nX:\\fremd", Kind::Folder, 0);
    for name in ["Rechnung\u{202E}fdp.exe", "a.txt\nX:\\Bilder\\b.\tjpg"] {
        b.add(dir, name, Kind::File(40 << 30), 0);
    }
    let mut rig = shown(small(), vec2(1280.0, 800.0));
    // the font for Linux has no sign for that, there it is a box
    rig.ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
    rig.state_mut().view.session.invent(Vec::new(), b.build(), Duration::ZERO);
    rig.state_mut().view.session.read("X:".as_ref());
    until(&mut rig, |v| !v.session.is_busy());
    fn texts(shape: &egui::Shape, all: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => all.push(text.galley.job.text.clone()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, all)),
            _ => {}
        }
    }
    let check = |rig: &Rig, wanted: &str| {
        let mut all = Vec::new();
        rig.output().shapes.iter().for_each(|s| texts(&s.shape, &mut all));
        all.extend(rig.root().children_recursive().flat_map(|n| {
            let n = n.accesskit_node();
            [n.label(), n.value()].into_iter().flatten()
        }));
        assert!(all.iter().any(|s| s.contains(wanted)), "{wanted}: {all:?}");
        // the program itself writes its lines one below the other only between names
        let bad =
            |s: &&String| s.contains(['\u{202E}', '\t']) || s.contains("\nX:\\fremd") || s.contains("\nX:\\Bilder");
        assert_eq!(all.iter().find(bad), None);
    };
    let (name, line) = ("Rechnung\u{FFFD}fdp.exe", "a.txt\u{FFFD}X:\\Bilder\\b.\u{FFFD}jpg");
    rig.state_mut().view.open.insert(1);
    rig.state_mut().view.rows_stale = true;
    rig.state_mut().view.dups_in = 1;
    rig.state_mut().view.session.invent_dups(alike(40 << 30, &[&[2, 3]]));
    for tab in [Tab::Folders, Tab::Files, Tab::Dups] {
        rig.state_mut().view.tab = tab;
        until(&mut rig, |v| tab != Tab::Files || v.files.hits.found == 2);
        rig.state_mut().view.pick(3, Modifiers::NONE);
        rig.run_steps(2);
        check(&rig, name);
        check(&rig, line);
    }
    // copied is what the system calls it
    rig.state_mut().view.copy_path();
    let copied = |a: &Action| matches!(a, Action::Copy(path) if path.contains("a.txt\nX:"));
    assert!(rig.state().view.actions.iter().any(copied));
    rig.state_mut().view.session.ask(vec![2, 3], Way::ForGood);
    until(&mut rig, |v| v.session.question().is_some());
    rig.run_steps(3);
    check(&rig, name);
    check(&rig, line);
    rig.state_mut().view.session.answer(false);
    let path = rig.state().view.session.tree().unwrap().path_of(3);
    let report = space::Report { done: "b.\tjpg ist wieder da.".into(), problems: vec![("Gesperrt.".into(), path)] };
    rig.state_mut().view.told(report, "Nicht alles");
    rig.run_steps(3);
    check(&rig, line);
    check(&rig, "b.\u{FFFD}jpg ist wieder da.");
}

/// A yes to duplicates first looks at the copies that stay, which is not deleting yet. When it is ended, that is said.
#[test]
fn looking_at_the_copies_is_not_called_deleting() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a", "b"] {
        std::fs::write(dir.path().join(name), [1; 9_000]).unwrap();
    }
    let path = space::scan::tidy(dir.path().to_str().unwrap());
    let mut rig = rig(vec2(1000.0, 700.0), Arc::new(nothing_stays), |view| view.session.read(&path));
    until(&mut rig, |v| v.session.tree().is_some() && !v.session.is_busy());
    rig.state_mut().view.settings.dup_least = 1;
    rig.state_mut().view.todo.push(Do::FindDups(0));
    until(&mut rig, |v| v.session.groups().is_some_and(|g| g.len() == 1));
    let first = rig.state().view.session.groups().unwrap()[0].ids[0];
    // the page is drawn before the answer counts, and once more before the program is told
    let yes = |rig: &mut Rig| {
        rig.state_mut().view.session.ask(vec![first], Way::ForGood);
        until(rig, |v| v.session.question().is_some());
        rig.state_mut().view.todo.push(Do::Answer(true));
        rig.step();
    };
    yes(&mut rig);
    rig.state_mut().view.todo.push(Do::StopDelete);
    rig.run_steps(3);
    rig.get_by_label_contains("Nichts wurde gelöscht.");
    assert!(rig.state().asked.is_empty() && !rig.state().view.session.is_busy());
    yes(&mut rig);
    rig.step();
    rig.get_by_label("Kopien werden geprüft …");
}

/// A thousand files with reasons are no better to read than a hundred, and take their time.
#[test]
fn a_long_report_says_how_much_is_left_out() {
    let mut rig = shown(small(), vec2(1280.0, 800.0));
    let problems = (0..50_000).map(|i| (format!("Grund {i}"), format!("X:/{i}").into())).collect();
    rig.state_mut().view.told(space::Report { done: String::new(), problems }, "Nicht alles");
    let lines = &rig.state().view.message.as_ref().unwrap().lines;
    assert_eq!((lines.len(), &*lines[199], &*lines[200]), (201, "Grund 99", "… und weitere: 49.900"));
}

/// Work on another thread may end without an answer. That is said, and the page goes on.
#[test]
fn a_crash_in_the_background_is_no_endless_wait() {
    let mut rig = shown(sample(), vec2(1000.0, 700.0));
    let ctx = rig.ctx.clone();
    rig.state_mut().view.tab = Tab::Files;
    until(&mut rig, |v| v.files.hits.found == 43);
    rig.state_mut().view.files.rx = Some(background(&ctx, || panic!("on purpose")));
    until(&mut rig, |v| v.message.is_some());
    assert!(rig.state().view.files.rx.is_none());
    rig.get_by_label_contains("Die Suche ist abgebrochen");
    key(&mut rig, Modifiers::NONE, Key::Enter);
    // typed again it works
    rig.state_mut().view.files.stale = true;
    until(&mut rig, |v| v.files.hits.found == 43);

    // the picture of another size crashes: it is not tried for ever, and that of this size comes
    let size = rig.state().view.tiles.shown.size;
    let other = Shown { size: [9, 9], ..rig.state().view.tiles.shown.clone() };
    rig.state_mut().view.tiles.rx = Some((background(&ctx, || panic!("on purpose")), other));
    until(&mut rig, |v| v.tiles.shown.size != size || v.tiles.tex.is_none());
    until(&mut rig, |v| v.tiles.shown.size == size && v.tiles.tex.is_some());

    let woken = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (ctx, seen) = (Context::default(), woken.clone());
    ctx.set_request_repaint_callback(move |_| seen.store(true, std::sync::atomic::Ordering::Relaxed));
    assert!(background(&ctx, || -> u8 { panic!("on purpose") }).recv().is_err());
    let since = Instant::now();
    while !woken.load(std::sync::atomic::Ordering::Relaxed) {
        assert!(since.elapsed().as_secs() < 20, "nobody wakes the window");
    }
}

/// Esc is the button "Cancel" in sight, and nothing else.
#[test]
fn escape_cancels() {
    let dir = tempfile::tempdir().unwrap();
    // so large that comparing them takes a while. Hardly anything is written, but something: Linux says of empty files that
    // they take up nothing, and those are not compared. On NTFS they take up their full size.
    let size = if cfg!(windows) { 512 << 20 } else { 4 << 30 };
    for name in ["a", "b", "c", "d"] {
        let mut file = std::fs::File::create(dir.path().join(name)).unwrap();
        std::io::Write::write_all(&mut file, b"a").unwrap();
        file.set_len(size).unwrap();
    }
    let path = space::scan::tidy(dir.path().to_str().unwrap());
    let mut rig = rig(vec2(1000.0, 700.0), Arc::new(nothing_stays), |view| view.session.read(&path));
    // it may have been read by then; then once more
    let escaped = |rig: &mut Rig| {
        (0..50).any(|_| {
            rig.state_mut().view.session.read(&path);
            rig.step();
            let reads = rig.state().view.session.reading().is_some();
            rig.key_press(Key::Escape);
            rig.step();
            reads && rig.state().view.session.reading().is_none()
        })
    };
    assert!(escaped(&mut rig));
    rig.state_mut().view.session.read(&path);
    until(&mut rig, |v| v.session.tree().is_some() && !v.session.is_busy());

    let compares = |rig: &Rig| rig.state().view.session.comparing().is_some();
    rig.state_mut().view.settings.dup_least = 1;
    rig.state_mut().view.todo.push(Do::FindDups(0));
    rig.run_steps(3);
    assert!(compares(&rig));
    // that one was for the search, and that one for a list where nobody sees the comparing
    rig.get_by_role_and_label(Role::TextInput, "Dateien suchen").focus();
    rig.run_steps(2);
    key(&mut rig, Modifiers::NONE, Key::Escape);
    assert!(compares(&rig) && rig.ctx.memory(|m| m.focused()).is_none());
    rig.state_mut().view.tab = Tab::Folders;
    key(&mut rig, Modifiers::NONE, Key::Escape);
    assert!(compares(&rig));
    rig.state_mut().view.tab = Tab::Dups;
    rig.run_steps(2);
    key(&mut rig, Modifiers::NONE, Key::Escape);
    assert!(!compares(&rig));
}

/// WCAG 4.1.3: what has happened is said without looking for it.
#[test]
fn results_are_announced() {
    let mut rig = shown(small(), vec2(1280.0, 800.0));
    let said = |rig: &Rig| {
        let all =
            rig.get_all_by_role(Role::Label).filter(|n| n.accesskit_node().live() == egui::accesskit::Live::Polite);
        all.filter_map(|n| n.accesskit_node().value()).collect::<Vec<_>>()
    };
    assert_eq!(said(&rig), [""; 0]);
    rig.state_mut().view.note = "Ordner ist wieder da.".into();
    rig.run_steps(2);
    assert_eq!(said(&rig), ["Ordner ist wieder da."]);
    // what is chosen is not news
    key(&mut rig, Modifiers::NONE, Key::ArrowDown);
    assert_eq!(said(&rig), [""; 0]);
    rig.state_mut().view.tab = Tab::Files;
    until(&mut rig, |v| v.files.hits.found == 2);
    assert_eq!(said(&rig), ["2 Dateien · 80,0 GB"]);
    rig.state_mut().view.tab = Tab::Dups;
    rig.state_mut().view.session.invent_dups(Vec::new());
    rig.run_steps(3);
    assert_eq!(said(&rig), ["Überall: keine Duplikate gefunden."]);
    rig.state_mut().view.session.invent_dups(alike(40 << 30, &[&[2, 3]]));
    rig.run_steps(3);
    assert_eq!(said(&rig), ["Überall: 1 Datei, 40,0 GB zu viel"]);
}

/// A computer without drives, or one that does not tell: that is said, and nothing turns for ever.
#[test]
fn without_drives_nothing_turns() {
    let mut rig = rig(vec2(800.0, 500.0), Arc::new(nothing_stays), |view| {
        view.session.invent(Vec::new(), small(), Duration::ZERO);
    });
    rig.get_by_label_contains("Kein Laufwerk gefunden");
    assert!(rig.query_by_role(Role::ProgressIndicator).is_none());
    rig.run_steps(30);
    assert!(pause(&rig) > Duration::from_secs(60), "{:?}", pause(&rig));
}

/// Nothing moves: nothing is drawn.
#[test]
fn at_rest_it_draws_nothing() {
    let mut rig = shown(sample(), vec2(1000.0, 700.0));
    rig.run_steps(30);
    rig.run();
    assert!(pause(&rig) > Duration::from_secs(60), "{:?}", pause(&rig));
}

/// How long a frame takes with 2.4 million entries, every folder open:
/// `cargo test -p space-window --release speed -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn speed() {
    let mut b = Builder::new("X:");
    let mut dirs = vec![0];
    for i in 0..2_400_000u32 {
        let dice = i.wrapping_mul(2_654_435_761) >> 8;
        let parent = dirs[dice as usize % dirs.len()];
        if i % 7 == 0 {
            dirs.push(b.add(parent, &format!("Ordner {i}"), Kind::Folder, 0));
        } else {
            let name = format!("datei nummer {i}.e{}", dice % 300);
            b.add(parent, &name, Kind::File(u64::from(dice % 100_000) * 50), dice * 100);
        }
    }
    let tree = b.build();
    let size = vec2(1600.0, 1000.0);
    let mut rig = shown(tree, size);
    let step = |rig: &mut Rig, name: &str, frames: usize| {
        let mut all: Vec<f64> = (0..frames)
            .map(|_| {
                let since = Instant::now();
                rig.step();
                since.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        let first = all[0];
        all.sort_by(f64::total_cmp);
        println!("{name}: first {first:.1} ms, median {:.2} ms, slowest {:.2} ms", all[frames / 2], all[frames - 1]);
    };
    step(&mut rig, "folders", 100);
    let some = dirs[dirs.len() / 2];
    let all: HashSet<u32> = dirs.into_iter().collect();
    rig.state_mut().view.open = all;
    rig.state_mut().view.rows_stale = true;
    step(&mut rig, "everything open", 100);
    rig.state_mut().view.todo.push(Do::Toggle(some));
    step(&mut rig, "one closed", 100);
    key(&mut rig, Modifiers::NONE, Key::End);
    step(&mut rig, "at the end", 100);
    rig.state_mut().view.tab = Tab::Files;
    step(&mut rig, "files", 100);
    until(&mut rig, |v| v.files.hits.ids.len() == MOST_ROWS);
    let map = rig.get_by_role(Role::Image).rect();
    rig.hover_at(map.center());
    step(&mut rig, "files, mouse on the map", 100);
    let ids = rig.state().view.files.hits.ids.clone();
    rig.state_mut().view.choose(ids);
    step(&mut rig, "100,000 chosen", 100);
    let folder = rig.state().view.session.tree().unwrap().kids(0)[0];
    let path = rig.state().view.session.tree().unwrap().path_of(folder);
    let n = *rig.state().view.session.tree().unwrap().node(folder);
    rig.state_mut().view.session.ask(vec![folder], Way::Bin);
    until(&mut rig, |v| v.session.question().is_some());
    rig.state_mut().view.session.answer(true);
    rig.state_mut().view.session.deleted(vec![Outcome { path, left: Left::Nothing, why: None }]);
    step(&mut rig, &format!("deleted {} files, {} folders", n.files, n.dirs), 100);
}
