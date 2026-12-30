//! In a program of its own, as the language is the same for all threads.

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::{Harness, kittest::NodeT, kittest::Queryable};
use space::dups::Group;
use space::scan::Drive;
use space::tree::{Builder, DENIED, Kind, Tree};
use space_window::{Tab, View};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn small() -> Tree {
    let mut b = Builder::new("X:");
    let dir = b.add(0, "Ordner", Kind::Folder, 0);
    b.add(dir, "eins.bin", Kind::File(40 << 30), 1_700_000_000);
    b.add(0, "zwei.bin", Kind::File(40 << 30), 1_600_000_000);
    let locked = b.add(0, "gesperrt", Kind::Folder, 0);
    b.flag(locked, DENIED);
    b.build()
}

/// The tests of this file change it one after the other.
static LANGUAGE: Mutex<()> = Mutex::new(());

/// The texts in the window, and whether each is whole.
fn texts(rig: &Harness<View>) -> Vec<(String, bool)> {
    let shapes = rig.output().shapes.iter();
    shapes
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some((t.galley.text().into(), !t.galley.elided)),
            _ => None,
        })
        .collect()
}

/// Shows this tree in a window of its own.
fn window(size: egui::Vec2, drives: Vec<Drive>, tree: Tree) -> Harness<'static, View> {
    let mut view = View::new(&egui::Context::default(), Arc::new(|_, ids| vec![None; ids.len()]));
    view.session.restore = Some(Arc::new(|paths| vec![Ok(()); paths.len()]));
    let path = PathBuf::from(&tree.path);
    view.session.invent(drives, tree, Duration::ZERO);
    view.session.read(&path);
    let mut rig = Harness::builder()
        .with_size(size)
        .with_context_setup(|ctx| egui_look::set_up(ctx, egui_look::Density::Normal))
        .build_ui_state(|ui, view: &mut View| _ = view.show(ui), view);
    rig.run_steps(3);
    rig
}

/// The files are searched on another thread.
fn show(rig: &mut Harness<View>, tab: Tab) {
    rig.state_mut().tab = tab;
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(5));
        rig.run_steps(2);
    }
}

/// Clicks the first row that begins like this.
fn click_row(rig: &mut Harness<View>, begin: &str) {
    let is = |n: &egui_kittest::Node<'_>| n.accesskit_node().label().is_some_and(|l| l.starts_with(begin));
    let at = rig.get_all_by_role(Role::Row).find(is).unwrap().rect().left_center() + vec2(60.0, 0.0);
    rig.hover_at(at);
    for pressed in [true, false] {
        let (button, modifiers) = (egui::PointerButton::Primary, egui::Modifiers::NONE);
        rig.event(egui::Event::PointerButton { pos: at, button, pressed, modifiers });
        rig.run_steps(2);
    }
}

/// Every text is within what it may be drawn in and in the window, and one of the rows is in sight.
fn assert_whole(rig: &Harness<View>, width: f32, what: &str) {
    let mut row = false;
    for s in &rig.output().shapes {
        let egui::Shape::Text(t) = &s.shape else { continue };
        let (at, name, clip) = (t.visual_bounding_rect(), t.galley.text(), s.clip_rect);
        let fits = at.right() <= clip.right().min(width) + 0.5 && at.left() >= clip.left() - 0.5;
        assert!(name.is_empty() || fits, "{what}, {name}: {at:?} in {clip:?}");
        row |= ["zwei.bin", "Ordner"].contains(&name) && at.top() > 80.0 && clip.contains_rect(at);
    }
    assert!(row, "{what}: no row in sight");
}

/// What would say nothing with only its beginning: a warning, how to go on, and the name of the file that is chosen.
#[test]
fn what_matters_is_whole() {
    let _one = LANGUAGE.lock();
    for (german, wide, wanted) in [
        (true, 720.0, &["1 Ordner nicht lesbar", "200,0 GB frei"][..]),
        (false, 720.0, &["1 folder not readable", "200.0 GB free"]),
        (true, 1060.0, &["1 Ordner nicht lesbar", "Duplikate nur hier? Ordner anklicken"]),
        (false, 1060.0, &["1 folder not readable", "Duplicates in one folder? Click it"]),
    ] {
        space::text::set_german(german);
        let path = PathBuf::from(if cfg!(windows) { "X:\\" } else { "/" });
        let mut b = Builder::new(&path);
        let mut dir = 0;
        for name in ["ein Ordner mit einem langen Namen", "darin noch einer, dessen Name kaum kürzer ist", "und einer"]
        {
            dir = b.add(dir, name, Kind::Folder, 0);
        }
        b.add(dir, "die Datei.bin", Kind::File(300 << 30), 1_700_000_000);
        let locked = b.add(0, "gesperrt", Kind::Folder, 0);
        b.flag(locked, DENIED);
        let drive = Drive {
            path: path.clone(),
            label: "Daten".into(),
            system: "NTFS".into(),
            total: 500 << 30,
            free: 200 << 30,
            local: true,
        };
        let mut rig = window(vec2(wide, 640.0), vec![drive], b.build());
        let all = texts(&rig);
        for text in wanted {
            assert!(all.contains(&((*text).into(), true)), "{wide}, {text}: {all:?}");
        }
        show(&mut rig, Tab::Files);
        click_row(&mut rig, "");
        let all = texts(&rig);
        let foot = |t: &(String, bool)| t.1 && t.0.starts_with('…') && t.0.ends_with("die Datei.bin");
        assert!(wide > 720.0 || all.iter().any(foot), "{all:?}");
    }
}

/// At the least width a window has, everything is whole or ends with "…", and something of the list is seen.
#[test]
fn nothing_is_cut_off_in_a_narrow_window() {
    let _one = LANGUAGE.lock();
    let size = vec2(720.0, 460.0);
    for german in [true, false] {
        space::text::set_german(german);
        let mut rig = window(size, Vec::new(), small());
        rig.state_mut().session.invent_dups(vec![Group { size: 40 << 30, ids: vec![2, 3] }]);
        for (tab, within) in
            [(Tab::Folders, false), (Tab::Files, false), (Tab::Dups, false), (Tab::Folders, true), (Tab::Dups, true)]
        {
            if within && tab == Tab::Folders {
                rig.state_mut().tab = tab;
                rig.run_steps(3);
                click_row(&mut rig, "Ordner,");
            }
            show(&mut rig, tab);
            assert_whole(&rig, size.x, &format!("{tab:?}"));
            let only =
                rig.query_all_by_label_contains(if german { "Nur „Ordner“" } else { "Search only “Ordner”" });
            assert_eq!(only.count() > 0, tab == Tab::Dups && within, "{tab:?}");
        }
    }
}
