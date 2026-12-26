//! In a program of its own, as the language is the same for all threads.

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::{Harness, kittest::NodeT, kittest::Queryable};
use space::dups::Group;
use space::tree::{Builder, DENIED, Kind, Tree};
use space_window::{Tab, View};
use std::sync::Arc;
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

/// At the least width a window has, everything is whole or ends with "…", and something of the list is seen.
#[test]
fn nothing_is_cut_off_in_a_narrow_window() {
    let size = vec2(720.0, 460.0);
    for german in [true, false] {
        space::text::set_german(german);
        let mut view = View::new(&egui::Context::default(), Arc::new(|_, ids| vec![None; ids.len()]));
        view.session.restore = Some(Arc::new(|paths| vec![Ok(()); paths.len()]));
        view.session.invent(Vec::new(), small(), Duration::ZERO);
        view.session.read("X:".as_ref());
        let mut rig = Harness::builder()
            .with_size(size)
            .with_context_setup(|ctx| egui_look::set_up(ctx, egui_look::Density::Normal))
            .build_ui_state(|ui, view: &mut View| _ = view.show(ui), view);
        rig.run_steps(3);
        rig.state_mut().session.invent_dups(vec![Group { size: 40 << 30, ids: vec![2, 3] }]);
        for (tab, within) in
            [(Tab::Folders, false), (Tab::Files, false), (Tab::Dups, false), (Tab::Folders, true), (Tab::Dups, true)]
        {
            if within && tab == Tab::Folders {
                rig.state_mut().tab = tab;
                rig.run_steps(3);
                let folder =
                    |n: &egui_kittest::Node<'_>| n.accesskit_node().label().is_some_and(|l| l.starts_with("Ordner,"));
                let at = rig.get_all_by_role(Role::Row).find(folder).unwrap().rect().left_center() + vec2(60.0, 0.0);
                rig.hover_at(at);
                for pressed in [true, false] {
                    let (button, modifiers) = (egui::PointerButton::Primary, egui::Modifiers::NONE);
                    rig.event(egui::Event::PointerButton { pos: at, button, pressed, modifiers });
                    rig.run_steps(1);
                }
            }
            rig.state_mut().tab = tab;
            // the files are searched on another thread
            for _ in 0..10 {
                std::thread::sleep(Duration::from_millis(5));
                rig.run_steps(2);
            }
            let mut row = false;
            for s in &rig.output().shapes {
                let egui::Shape::Text(t) = &s.shape else { continue };
                let (at, name, clip) = (t.visual_bounding_rect(), t.galley.text(), s.clip_rect);
                if name.is_empty() {
                    continue;
                }
                assert!(
                    at.right() <= clip.right().min(size.x) + 0.5 && at.left() >= clip.left() - 0.5,
                    "{tab:?}, {name}: {at:?} in {clip:?}"
                );
                row |= ["zwei.bin", "Ordner"].contains(&name) && at.top() > 80.0 && clip.contains_rect(at);
            }
            assert!(row, "{tab:?}: no row in sight");
            let only =
                rig.query_all_by_label_contains(if german { "Nur „Ordner“" } else { "Search only “Ordner”" });
            assert_eq!(only.count() > 0, tab == Tab::Dups && within, "{tab:?}");
        }
    }
}
