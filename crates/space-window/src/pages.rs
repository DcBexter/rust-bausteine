//! How the page looks: the drives to choose from, the lists with the map below them, and the questions in front.

use crate::parts::{
    Col, Table, announce, body, cut, icons, number, progress_bar, share_cell, spinner, swatch, tab_button, text, title,
    usage_bar, weak,
};
use crate::parts::{item, name_of, paint_row, path_text, say, short, width};
use crate::rows::{Rows, reveal_name};
use crate::sort::Key::{By, Share};
use crate::{Do, MOST_ROWS, Message, Tab, View, color};
use egui::accesskit::Role;
use egui::{
    Align, Align2, CentralPanel, Color32, FontId, Frame, IdSalt, Layout, Margin, Panel, Pos2, Rect, Response, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use egui_look::{bold, context_menu, icon, icon_button, menu_button, pal, sizes, step};
use space::dups::{self, Which};
use space::map::FREE;
use space::scan::Drive;
use space::search::By::{Alloc, Dirs, Files, Folder, Name, Size, Time};
use space::text::{bytes, count, decimal, files, german, harmless, percent, t};
use space::tree::{GONE, NONE, Tree};
use space::{Action, Question, Way};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

/// egui only draws the edge of a panel stronger under the mouse, not when the keyboard is at it, and calls every one
/// "Resize panel".
fn name_edge(ui: &Ui, panel: &str, name: &str, edge: [Pos2; 2]) {
    // as egui names what it drags there
    let id = ui.scope_id().with_salt(IdSalt::new(panel)).with("__resize");
    ui.ctx().accesskit_node_builder(id, |node| node.set_label(name));
    if ui.memory(|m| m.has_focus(id)) {
        ui.painter().line_segment(edge, Stroke::new(2.0, pal(ui).accent));
    }
}

/// The panels keep the distances themselves, whatever is around the page.
fn frame(ui: &Ui, x: f32, y: f32) -> Frame {
    Frame::new().fill(ui.visuals().panel_fill).inner_margin(Margin::from(vec2(x, y)))
}

impl View {
    pub(crate) fn page(&mut self, ui: &mut Ui) {
        // `search` knows better, where it is drawn
        self.files.typing = false;
        if self.session.reading().is_some_and(|(_, all)| all) {
            self.list = None;
            return self.progress(ui);
        }
        let Some(tree) = self.session.tree().cloned() else {
            self.list = None;
            return self.start_page(ui);
        };
        Panel::top("space head").frame(frame(ui, step::L, step::S)).show(ui, |ui| self.head(ui, &tree));
        Panel::bottom("space foot").frame(frame(ui, step::L, step::S)).show(ui, |ui| self.foot(ui, &tree));
        let (high, wide) = (ui.available_height(), ui.available_width());
        // in a narrow window the names need the room
        self.room = (wide >= 820.0, high > 260.0);
        if self.settings.map && self.room.1 {
            let p = Panel::bottom("space map").resizable(true).default_size(high * 0.4);
            let p = p.size_range(90.0..=(high - 150.0).max(91.0));
            let r = p.frame(frame(ui, step::S, step::XS)).show(ui, |ui| self.map(ui, &tree)).response.rect;
            let name = t("Größe der Kachelkarte", "Size of the tile map");
            name_edge(ui, "space map", name, [r.left_top(), r.right_top()]);
        }
        self.type_list = None;
        if self.settings.types && self.room.0 {
            let p = Panel::right("space types").resizable(true).default_size((wide * 0.28).min(370.0));
            let p = p.size_range(200.0..=(wide * 0.45).max(201.0));
            let r = p.frame(frame(ui, step::S, step::XS)).show(ui, |ui| self.types(ui, &tree)).response.rect;
            let name = t("Breite der Dateitypen", "Width of the file types");
            name_edge(ui, "space types", name, [r.left_top(), r.left_bottom()]);
        }
        CentralPanel::default().frame(frame(ui, step::S, step::XS)).show(ui, |ui| {
            self.tabs(ui, &tree);
            match self.tab {
                Tab::Folders => self.folder_list(ui, &tree),
                Tab::Files => self.file_list(ui, &tree),
                Tab::Dups => self.dup_list(ui, &tree),
            }
        });
    }

    // ---- choosing and reading

    fn start_page(&mut self, ui: &mut Ui) {
        CentralPanel::default().frame(frame(ui, step::L, step::L)).show(ui, |ui| {
            let wide = ui.available_width().min(760.0);
            ui.vertical_centered(|ui| {
                ui.set_width(wide);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.label(title(t("Was braucht so viel Platz?", "What takes up so much space?"), 24.0));
                    let how = t(
                        "Laufwerk oder Ordner wählen. Dabei wird nur gelesen.",
                        "Choose a drive or a folder. It is only read.",
                    );
                    ui.label(weak(ui, how));
                    ui.add_space(step::S);
                    // the button below must be seen, however many drives there are
                    let left = (ui.available_height() - sizes(ui.ctx()).height - step::XL).max(120.0);
                    ScrollArea::vertical().max_height(left).show(ui, |ui| self.drive_cards(ui));
                    ui.add_space(step::S);
                    ui.horizontal(|ui| {
                        if egui_look::button(ui, t("Ordner wählen …", "Choose a folder …")).clicked() {
                            self.todo.push(Do::Ask(Action::PickFolder));
                        }
                        let first = self.session.offers.elevate_first && self.session.could_elevate();
                        if first && self.session.drives.iter().any(Drive::wants_admin) {
                            let text = t(
                                "Für ein Laufwerk fragt Windows gleich nach Administratorrechten. Damit werden auch gesperrte Ordner gelesen.",
                                "For a drive, Windows will ask for administrator rights. With them, locked folders are read too.",
                            );
                            ui.add(egui::Label::new(weak(ui, text).small()).wrap());
                        }
                    });
                });
            });
        });
    }

    fn drive_cards(&mut self, ui: &mut Ui) {
        for d in &self.session.drives {
            if drive_card(ui, d) {
                self.todo.push(Do::Read(d.path.clone()));
            }
        }
        if self.session.drives.is_empty() {
            if self.session.is_listing() {
                ui.horizontal(|ui| {
                    let sign = spinner(ui, sizes(ui.ctx()).height);
                    sign.labelled_by(ui.label(t("Laufwerke werden gesucht …", "Looking for drives …")).id);
                });
            } else {
                let none = t(
                    "Kein Laufwerk gefunden. Ein Ordner lässt sich trotzdem wählen.",
                    "No drive found. You can still choose a folder.",
                );
                ui.label(none);
            }
        }
    }

    fn progress(&mut self, ui: &mut Ui) {
        let Some((job, _)) = self.session.reading() else { return };
        let (n, d, b) = (job.p.files.load(Relaxed), job.p.dirs.load(Relaxed), job.p.bytes.load(Relaxed));
        // only the file table knows how much is still to come; otherwise what is used on the drive says it
        let table = job.p.done.load(Relaxed) as f32 / 1000.0;
        let used = self.session.drives.iter().find(|d| d.path == job.path).map_or(0, Drive::used);
        let done = if table > 0.0 || used == 0 { table } else { (b as f32 / used as f32).min(0.99) };
        let head = format!("{} {}", path_text(&job.path), t("wird eingelesen", "is being read"));
        let since = job.since.elapsed().as_secs_f64();
        let so_far = if job.asks && n == 0 && d == 0 && done == 0.0 {
            t("Wartet auf die Administratorrechte …", "Waiting for the administrator rights …").to_owned()
        } else {
            format!("{} · {} {}", files(n as u64), count(d as u64), t("Ordner", "folders"))
        };
        CentralPanel::default().frame(frame(ui, step::L, step::L)).show(ui, |ui| {
            // look: where the page begins, depending on the height of the window
            ui.add_space(ui.available_height() * 0.28);
            ui.vertical_centered(|ui| {
                let room = ui.available_width();
                let head = cut(ui, room, |ui| ui.label(title(head, 20.0))).id;
                ui.label(so_far);
                ui.label(weak(ui, format!("{} · {} s", bytes(b), decimal(since, 1))));
                ui.add_space(step::S);
                let sign = if done > 0.0 { progress_bar(ui, 360.0, done) } else { spinner(ui, 28.0) };
                sign.labelled_by(head);
                ui.add_space(step::S);
                if egui_look::button(ui, t("Abbrechen", "Cancel")).clicked() {
                    self.todo.push(Do::Stop);
                }
            });
        });
    }

    // ---- above and below the lists

    fn head(&mut self, ui: &mut Ui, tree: &Tree) {
        let p = pal(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = step::XS;
            self.head_buttons(ui, tree);
            ui.spacing_mut().item_spacing.x = step::S;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.options_button(ui);
                if ui.available_width() > 560.0 {
                    self.how_read(ui, tree);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.what_was_read(ui, tree, p));
            });
        });
    }

    fn head_buttons(&mut self, ui: &mut Ui, tree: &Tree) {
        let idle = self.session.deleting().is_none() && !self.session.is_restoring();
        let home = t("Anderes Laufwerk oder anderen Ordner wählen", "Choose another drive or folder");
        if ui.add_enabled_ui(idle, |ui| icon_button(ui, icon::HOUSE, home)).inner.clicked() {
            self.todo.push(Do::Home);
        }
        if self.session.reading().is_some() {
            if icon_button(ui, icon::X, t("Abbrechen (Esc)", "Cancel (Esc)")).clicked() {
                self.todo.push(Do::Stop);
            }
        } else {
            let again = t("Neu einlesen (F5)", "Read again (F5)");
            if ui.add_enabled_ui(idle, |ui| icon_button(ui, icon::ARROW_CLOCKWISE, again)).inner.clicked() {
                self.todo.push(Do::ReadAgain(tree.root));
            }
        }
        if self.session.restore.is_some() {
            let back = t(
                "Rückgängig: aus dem Papierkorb zurückholen (Strg+Z)",
                "Undo: bring back from the recycle bin (Ctrl+Z)",
            );
            let can = self.session.can_undo();
            if ui.add_enabled_ui(can, |ui| icon_button(ui, icon::ARROW_U_UP_LEFT, back)).inner.clicked() {
                self.todo.push(Do::Undo);
            }
        }
    }

    fn how_read(&self, ui: &mut Ui, tree: &Tree) {
        let root = tree.node(tree.root);
        let (took, by_table, note) = self.session.how();
        let all = count(root.files as u64 + root.dirs as u64);
        let text = format!("{all} {} {} s", t("Einträge in", "entries in"), decimal(took.as_secs_f64(), 1));
        let how = if by_table {
            t("Direkt aus der Dateitabelle des Laufwerks gelesen", "Read straight from the file table of the drive")
        } else {
            t("Ordner für Ordner gelesen", "Read folder by folder")
        };
        let how: String = [how].into_iter().chain(note.into_iter().flat_map(|n| ["\n", n])).collect();
        ui.label(weak(ui, text)).on_hover_text(how);
    }

    fn what_was_read(&mut self, ui: &mut Ui, tree: &Tree, p: &egui_look::Pal) {
        let whole = space::scan::is_drive(&tree.path);
        let sign = if whole { icon::HARD_DRIVE } else { icon::FOLDER };
        ui.label(RichText::new(sign).font(icons(16.0)).color(p.accent));
        let drive = self.session.drive().cloned();
        let name = title(drive.as_ref().map_or_else(|| path_text(&tree.path), drive_name), 15.0);
        let room = ui.available_width() - ui.spacing().item_spacing.x;
        let root = tree.node(tree.root);
        let unread = self.unread().map_or(0.0, |text| width(ui, text) + ui.spacing().item_spacing.x);
        let Some(d) = drive else {
            let figures = format!("{} · {}", bytes(root.alloc), files(root.files as u64));
            let room = room - width(ui, &figures) - unread;
            cut(ui, room, |ui| ui.label(name)).on_hover_text(path_text(&tree.path));
            ui.label(figures);
            self.unread_label(ui, tree);
            return;
        };
        // in a small window that something is missing matters more than how much is used, which the bar shows as well
        let room = room - unread;
        cut(ui, room * 0.4, |ui| ui.label(name));
        let free = format!("{} {}", bytes(d.free), t("frei", "free"));
        let whole = format!("{} {} {} · {free}", bytes(d.used()), t("von", "of"), bytes(d.total));
        let gap = ui.spacing().item_spacing.x;
        let room = ui.available_width() - unread - gap;
        let bar = (room * 0.28).clamp(60.0, 280.0);
        usage_bar(ui, vec2(bar, 10.0), d.used() as f32 / d.total.max(1) as f32, &whole);
        let room = room - bar;
        let text = if width(ui, &whole) <= room { &whole } else { &free };
        cut(ui, room, |ui| ui.label(text)).on_hover_text(&whole);
        self.unread_label(ui, tree);
    }

    /// What reading could not see.
    fn unread(&self) -> Option<String> {
        let not = t("nicht lesbar", "not readable");
        let (lost, denied) = (self.session.hidden(), self.session.denied());
        if lost > 0 {
            return Some(format!("{} {not}", bytes(lost)));
        }
        let folders = if denied == 1 { t("Ordner", "folder") } else { t("Ordner", "folders") };
        (denied > 0).then(|| format!("{} {folders} {not}", count(denied as u64)))
    }

    /// Where administrator rights may help, a click asks for them.
    fn unread_label(&mut self, ui: &mut Ui, tree: &Tree) {
        let Some(text) = self.unread() else { return };
        let text = RichText::new(text).color(pal(ui).warn);
        let missing = t(
            "Was darin liegt, fehlt in der Summe. In der Liste tragen solche Ordner ein Schloss.",
            "What is in there is missing from the sum. Such folders have a lock in the list.",
        );
        let room = ui.available_width();
        if !self.session.could_elevate() {
            cut(ui, room, |ui| ui.label(text)).on_hover_text(missing);
            return;
        }
        let again = t("Als Administrator neu einlesen", "Read again as administrator");
        if cut(ui, room, |ui| ui.link(text)).on_hover_text(format!("{again}\n{missing}")).clicked() {
            self.todo.push(Do::Ask(Action::Elevate(tree.path.clone())));
        }
    }

    fn options_button(&mut self, ui: &mut Ui) {
        let r = icon_button(ui, icon::SLIDERS_HORIZONTAL, t("Ansicht", "View"));
        let open = egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        let changed = open.show(|ui| {
            ui.spacing_mut().button_padding.x = step::S;
            egui_look::menu_rows(ui, Some(r.rect), |ui| self.options(ui))
        });
        if changed.is_some_and(|c| c.inner) {
            self.actions.push(Action::Save);
        }
    }

    /// What is going on, what was done, or what is chosen; and what can be done with it.
    fn foot(&mut self, ui: &mut Ui, tree: &Tree) {
        ui.horizontal(|ui| {
            let high = sizes(ui.ctx()).height;
            ui.set_min_height(high);
            if self.what_goes_on(ui, high) {
                return;
            }
            let (many, sum) = self.sel.sum;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if many > 0 {
                    self.foot_buttons(ui, many, sum);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.what_is_chosen(ui, tree, many));
            });
        });
    }

    /// Deleting, bringing back or reading. False when there is nothing of that.
    fn what_goes_on(&mut self, ui: &mut Ui, high: f32) -> bool {
        if let Some((way, at, of)) = self.session.deleting() {
            let so_far = |what| format!("{what} {} {} {}", count(at as u64), t("von", "of"), count(of as u64));
            let text = match way {
                _ if self.session.is_checking() => t("Kopien werden geprüft …", "Copies are being checked …").into(),
                Way::ForGood => so_far(t("Wird gelöscht:", "Deleting:")),
                Way::Bin => so_far(t("In den Papierkorb:", "To the recycle bin:")),
            };
            spinner(ui, high).labelled_by(ui.label(text).id);
            if egui_look::button(ui, t("Abbrechen", "Cancel")).clicked() {
                self.todo.push(Do::StopDelete);
            }
            return true;
        }
        if self.session.is_restoring() {
            let what = t("Wird aus dem Papierkorb zurückgeholt …", "Being brought back from the recycle bin …");
            let sign = spinner(ui, high);
            let text = ui.label(what);
            announce(&text, what);
            sign.labelled_by(text.id);
            return true;
        }
        let Some((job, _)) = self.session.reading() else { return false };
        let sign = spinner(ui, high);
        let found = format!("… {}", files(job.p.files.load(Relaxed) as u64));
        let room = ui.available_width() - ui.spacing().item_spacing.x - width(ui, &found);
        sign.labelled_by(cut(ui, room, |ui| ui.label(path_text(&job.path))).id);
        ui.label(found);
        true
    }

    /// What was done, or what is chosen.
    fn what_is_chosen(&self, ui: &mut Ui, tree: &Tree, many: usize) {
        let line = if !self.note.is_empty() {
            RichText::new(format!("{}  {}", icon::CHECK_CIRCLE, self.note)).color(pal(ui).good)
        } else if many == 1
            && let Some(id) = Self::only_one(&self.sel.ids, tree)
        {
            // the name at its end matters most
            let (path, room) = (path_text(&tree.path_of(id)), ui.available_width());
            let end = end_of(&path, |end| width(ui, end) <= room);
            ui.add(egui::Label::new(weak(ui, end)).truncate()).on_hover_text(path);
            return;
        } else if many > 0 {
            weak(ui, format!("{} {}", count(many as u64), t("ausgewählt", "selected")))
        } else {
            let how = t(
                "Nichts ausgewählt. Mit Strg oder Umschalt mehrere auf einmal.",
                "Nothing selected. Ctrl or Shift for several at once.",
            );
            weak(ui, how)
        };
        let shown = ui.add(egui::Label::new(line).truncate());
        if !self.note.is_empty() {
            announce(&shown, &self.note);
        }
    }

    /// The one that counts: the others lie in it.
    fn only_one(ids: &std::collections::HashSet<u32>, tree: &Tree) -> Option<u32> {
        let mut ids = ids.iter().copied();
        let first = ids.next()?;
        Some(ids.fold(first, |outer, i| if tree.up(outer).any(|a| a == i) { i } else { outer }))
    }

    fn foot_buttons(&mut self, ui: &mut Ui, many: usize, sum: u64) {
        // from the right
        let busy = self.session.is_busy();
        ui.add_enabled_ui(!busy, |ui| {
            let bin = format!("{} {}", bytes(sum), t("in den Papierkorb", "to the recycle bin"));
            if egui_look::main_button(ui, &bin).clicked() {
                self.todo.push(Do::Delete(Way::Bin));
            }
            if egui_look::button(ui, t("Endgültig löschen …", "Delete for good …")).clicked() {
                self.todo.push(Do::Delete(Way::ForGood));
            }
        });
        ui.spacing_mut().item_spacing.x = step::XS;
        if icon_button(ui, icon::COPY, t("Pfad kopieren (Strg+C)", "Copy the path (Ctrl+C)")).clicked() {
            self.todo.push(Do::CopyPath);
        }
        if many == 1 && self.sel.cur != NONE {
            if icon_button(ui, icon::FOLDER_OPEN, reveal_name()).clicked() {
                self.todo.push(Do::Reveal);
            }
            if icon_button(ui, icon::ARROW_SQUARE_OUT, t("Öffnen", "Open")).clicked() {
                self.todo.push(Do::Open);
            }
        }
    }

    // ---- lists

    fn tabs(&mut self, ui: &mut Ui, tree: &Tree) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (tab, name) in [
                (Tab::Folders, t("Ordner", "Folders")),
                (Tab::Files, t("Dateien", "Files")),
                (Tab::Dups, t("Duplikate", "Duplicates")),
            ] {
                if tab_button(ui, name, self.tab == tab) {
                    self.tab = tab;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.search(ui);
                ui.spacing_mut().item_spacing.x = step::S;
                // only its beginning would say nothing
                let hint = self.tab_hint(tree);
                if ui.available_width() >= width(ui, &hint) {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.label(weak(ui, hint)));
                }
            });
        });
    }

    /// Where duplicates are looked for, and how to change that.
    fn tab_hint(&self, tree: &Tree) -> String {
        let within = self.dups_in != tree.root;
        let hint = match self.tab {
            Tab::Folders if within => {
                let only = t("Duplikate nur in", "Duplicates only in");
                return format!("{only} {}", quoted(tree, self.dups_in));
            }
            Tab::Folders => t("Duplikate nur hier? Ordner anklicken", "Duplicates in one folder? Click it"),
            Tab::Files => t("Zeigt Dateien aus allen Ordnern", "Shows files from all folders"),
            Tab::Dups if within => t("Anderer Ordner? Unter „Ordner“ wählen", "Another one? Pick it in “Folders”"),
            Tab::Dups => t("Nur ein Ordner? Unter „Ordner“ wählen", "Just one folder? Pick it in “Folders”"),
        };
        hint.into()
    }

    fn search(&mut self, ui: &mut Ui) {
        let hint =
            format!("{}  {}", icon::MAGNIFYING_GLASS, t("Dateien suchen, auch *.mp4", "Search files, also *.mp4"));
        let edit = egui::TextEdit::singleline(&mut self.files.query).hint_text(weak(ui, hint));
        let r = ui.add(edit.desired_width(ui.available_width().min(260.0)).align(Align2::LEFT_CENTER));
        self.files.typing = r.has_focus();
        r.ctx.accesskit_node_builder(r.id, |node| node.set_label(t("Dateien suchen", "Search files")));
        if std::mem::take(&mut self.files.focus) {
            r.request_focus();
        }
        // Esc has taken the focus away already
        let left = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) && !self.files.query.is_empty();
        if left {
            self.files.query.clear();
        }
        if r.changed() || left {
            (self.files.stale, self.tab) = (true, Tab::Files);
        }
    }

    fn folder_list(&mut self, ui: &mut Ui, tree: &Arc<Tree>) {
        let cols: [Col; 7] = [
            (t("Name", "Name"), 0.0, false, By(Name), ""),
            (t("Anteil", "Share"), 88.0, false, Share, t("Anteil am Ordner darüber", "Share of the folder above")),
            (t("Belegt", "Allocated"), 82.0, true, By(Alloc), allocated()),
            (t("Dateien", "Files"), 78.0, true, By(Files), ""),
            (t("Geändert", "Modified"), 92.0, true, By(Time), ""),
            (t("Größe", "Size"), 82.0, true, By(Size), content()),
            (t("Ordner", "Folders"), 70.0, true, By(Dirs), ""),
        ];
        let scroll = std::mem::take(&mut self.scroll);
        let rows = std::mem::take(&mut self.rows);
        let table = Table {
            name: t("Ordner", "Folders"),
            cols: &cols,
            widths: self.widths.entry("folders").or_default(),
            sorted: self.sorted,
            rows: rows.len(),
            at: rows.iter().position(|r| r.0 == self.sel.cur),
            scroll,
            menu: std::mem::take(&mut self.menu),
            main: true,
        };
        let mut painter =
            Rows { session: &self.session, tree, sel: &self.sel, colors: &self.colors, todo: &mut self.todo };
        let open = &self.open;
        let shown = table.show(ui, |ui, i, cells, r| {
            let (id, deep) = rows[i];
            painter.folder(ui, cells, r, id, deep, open.contains(&id));
        });
        (self.rows, self.list) = (rows, Some(shown.list));
        if let Some(sorted) = shown.sorted {
            (self.sorted, self.rows_stale) = (sorted, true);
        }
    }

    fn file_cols() -> [Col; 5] {
        [
            (t("Name", "Name"), 0.0, false, By(Name), ""),
            (t("Ordner", "Folder"), 260.0, false, By(Folder), ""),
            (t("Belegt", "Allocated"), 82.0, true, By(Alloc), allocated()),
            (t("Geändert", "Modified"), 92.0, true, By(Time), ""),
            (t("Größe", "Size"), 82.0, true, By(Size), content()),
        ]
    }

    fn file_list(&mut self, ui: &mut Ui, tree: &Arc<Tree>) {
        ui.horizontal(|ui| {
            if let Some(e) = self.files.only {
                let text = format!("{}  {}", ext_name(tree, e), icon::X);
                let tip = t("Wieder alle Typen zeigen", "Show all types again");
                if ui.button(text).on_hover_text(tip).clicked() {
                    (self.files.only, self.files.stale) = (None, true);
                }
            }
            let hits = &self.files.hits;
            let mut text = format!("{} · {}", files(hits.found as u64), bytes(hits.alloc));
            if hits.found > MOST_ROWS {
                let first = t("gezeigt werden die ersten", "showing the first");
                text += &format!(" · {first} {}", count(MOST_ROWS as u64));
            }
            let shown = ui.add(egui::Label::new(weak(ui, &text)).truncate());
            announce(&shown, &text);
        });
        let hits = std::mem::take(&mut self.files.hits);
        if hits.ids.is_empty() && self.files.rx.is_none() {
            ui.label(t("Nichts gefunden.", "Nothing found."));
        }
        let scroll = std::mem::take(&mut self.scroll);
        let table = Table {
            name: t("Dateien", "Files"),
            cols: &Self::file_cols(),
            widths: self.widths.entry("files").or_default(),
            sorted: self.files.sorted,
            rows: hits.ids.len(),
            at: hits.ids.iter().position(|&i| i == self.sel.cur),
            scroll,
            menu: std::mem::take(&mut self.menu),
            main: true,
        };
        let mut painter =
            Rows { session: &self.session, tree, sel: &self.sel, colors: &self.colors, todo: &mut self.todo };
        let shown = table.show(ui, |ui, i, cells, r| painter.file(ui, cells, r, hits.ids[i]));
        (self.files.hits, self.list) = (hits, Some(shown.list));
        if let Some(sorted) = shown.sorted {
            (self.files.sorted, self.files.stale) = (sorted, true);
        }
    }

    fn dup_bar(&mut self, ui: &mut Ui, tree: &Tree) {
        if let Some(p) = self.session.comparing() {
            let (read, total) = (p.read.load(Relaxed), p.total.load(Relaxed));
            let part = read as f32 / total.max(1) as f32;
            let place = place(tree, self.session.searched());
            let text = format!("{place}: {} {} {}", bytes(read), t("von", "of"), bytes(total));
            progress_bar(ui, 220.0, part).labelled_by(ui.label(text).id);
            if egui_look::button(ui, t("Abbrechen", "Cancel")).clicked() {
                self.todo.push(Do::StopDups);
            }
            return;
        }
        self.find_buttons(ui, tree);
        let name = |b: u64| format!("{} {}", t("ab", "from"), if b <= 1 { "1 B".into() } else { bytes(b) });
        let before = self.settings.dup_least;
        let combo = egui::ComboBox::from_id_salt("least").selected_text(name(before)).show_ui(ui, |ui| {
            for b in [1, 100 << 10, 1 << 20, 10 << 20, 100 << 20] {
                ui.selectable_value(&mut self.settings.dup_least, b, name(b));
            }
        });
        let what = t("Kleinste Datei", "Smallest file");
        combo.response.ctx.accesskit_node_builder(combo.response.id, |node| node.set_label(what));
        if before != self.settings.dup_least {
            self.actions.push(Action::Save);
        }
        let Some(groups) = self.session.groups().filter(|g| !g.is_empty()) else { return };
        let (todo, folders) = (&mut self.todo, &mut self.spare);
        let name = t("Markieren", "Mark");
        let menu = menu_button(ui, format!("{name} {}", icon::CARET_DOWN), |ui| {
            mark_menu(ui, todo, tree, folders.get_or_insert_with(|| dups::spare_folders(tree, groups)));
        });
        if menu.inner.is_none() {
            self.spare = None;
        }
        menu.response.ctx.accesskit_node_builder(menu.response.id, |node| node.set_label(name));
        let (many, size) = dups::spare(groups);
        let place = place(tree, self.session.searched());
        let text = format!("{place}: {}, {} {}", files(many), bytes(size), t("zu viel", "can be freed"));
        // beside the buttons or cut, but not in a line of its own, and not when only its beginning would be left
        let room = ui.available_size_before_wrap().x;
        if room > 60.0 {
            let shown = cut(ui, room, |ui| ui.label(weak(ui, &text)));
            announce(&shown, &text);
            shown.on_hover_text(text);
        }
    }

    /// They say where is searched: in the folder that was chosen last among the folders, or everywhere.
    fn find_buttons(&mut self, ui: &mut Ui, tree: &Tree) {
        // one main button per window: while something is chosen, that is the one for the recycle bin
        let first = if self.sel.ids.is_empty() { egui_look::main_button } else { egui_look::button };
        let within = self.dups_in != tree.root;
        // with one more there would be a third row in a small window, and none of the list
        let narrow = within && ui.available_width() < 480.0;
        let all = if narrow { t("Alles", "All") } else { t("Alles durchsuchen", "Search everything") };
        let whole = format!("{} {}", t("Vergleicht alle Dateien in", "Compares all files in"), path_text(&tree.path));
        if within {
            let name = quoted(tree, self.dups_in);
            let text = if german() { format!("Nur {name} durchsuchen") } else { format!("Search only {name}") };
            let tip = t(
                "Vergleicht nur Dateien in diesem Ordner und seinen Unterordnern.",
                "Compares only files in this folder and the folders in it.",
            );
            let tip = format!("{}\n{tip}", path_text(&tree.path_of(self.dups_in)));
            if first(ui, &text).on_hover_text(tip).clicked() {
                self.todo.push(Do::FindDups(self.dups_in));
            }
        }
        let everywhere = if within { egui_look::button } else { first };
        if everywhere(ui, all).on_hover_text(whole).clicked() {
            self.todo.push(Do::FindDups(tree.root));
        }
    }

    fn dup_list(&mut self, ui: &mut Ui, tree: &Arc<Tree>) {
        ui.add_space(step::XS);
        ui.horizontal_wrapped(|ui| self.dup_bar(ui, tree));
        ui.add_space(step::XS);
        let Some(groups) = self.session.groups() else {
            for text in [
                t(
                    "Findet Dateien mit gleichem Inhalt, auch wenn sie verschieden heißen.",
                    "Finds files with the same content, even under different names.",
                ),
                t(
                    "Durchsucht wird, was auf dem Knopf steht: alles oder nur der Ordner, der unter „Ordner“ angeklickt ist.",
                    "The button says what is searched: everything, or only the folder that is clicked under “Folders”.",
                ),
            ] {
                ui.label(weak(ui, text));
            }
            return;
        };
        if groups.is_empty() {
            let none = t("keine Duplikate gefunden.", "no duplicates found.");
            let text = format!("{}: {none}", place(tree, self.session.searched()));
            announce(&ui.label(&text), &text);
            return;
        }
        let (scroll, lines) = (std::mem::take(&mut self.scroll), &self.lines);
        let cols = Self::file_cols();
        let table = Table {
            name: t("Duplikate", "Duplicates"),
            cols: &cols,
            widths: self.widths.entry("files").or_default(),
            sorted: self.session.dup_order().into(),
            rows: lines.len(),
            at: lines.iter().position(|&l| l == Ok(self.sel.cur)),
            scroll,
            menu: std::mem::take(&mut self.menu),
            main: true,
        };
        let mut painter =
            Rows { session: &self.session, tree, sel: &self.sel, colors: &self.colors, todo: &mut self.todo };
        let shown = table.show(ui, |ui, i, cells, r| match lines[i] {
            Ok(id) => painter.file(ui, cells, r, id),
            Err(g) => {
                let Some(g) = groups.get(g) else { return };
                let spare = bytes(g.spare());
                let text = format!("{} × {} · {spare} {}", g.ids.len(), bytes(g.size), t("zu viel", "can be freed"));
                r.widget_info(|| WidgetInfo::labeled(Role::Row, true, &text));
                ui.painter().rect_filled(r.rect.shrink2(vec2(0.0, 1.0)), 4.0, pal(ui).card);
                let at = r.rect.left_center() + vec2(step::S, 0.0);
                ui.painter().text(at, Align2::LEFT_CENTER, text, bold(body(ui) - 0.5), pal(ui).text);
            }
        });
        self.list = Some(shown.list);
        if let Some(sorted) = shown.sorted {
            self.session.sort_dups(sorted.order());
            self.scroll = true;
        }
    }

    fn types(&mut self, ui: &mut Ui, tree: &Arc<Tree>) {
        ui.horizontal(|ui| {
            ui.set_min_height(sizes(ui.ctx()).height);
            ui.label(title(t("Dateitypen", "File types"), Self::text_size(ui)));
            if self.only.is_some() && ui.link(t("Alle zeigen", "Show all")).clicked() {
                self.todo.push(Do::Only(None));
            }
        });
        let cols: [Col; 4] = [
            (t("Typ", "Type"), 0.0, false, By(Name), ""),
            (t("Anteil", "Share"), 72.0, false, Share, t("Anteil an allem", "Share of everything")),
            (t("Belegt", "Allocated"), 76.0, true, By(Alloc), allocated()),
            (t("Dateien", "Files"), 72.0, true, By(Files), ""),
        ];
        let (scroll, menu) = std::mem::take(&mut self.type_moved);
        let mut clicked = None;
        let (types, colors, only, todo) = (&self.types, &self.colors, self.only, &mut self.todo);
        let table = Table {
            name: t("Dateitypen", "File types"),
            cols: &cols,
            widths: self.widths.entry("types").or_default(),
            sorted: self.types_sorted,
            rows: types.len(),
            at: Some(types.iter().position(|&e| e == self.type_cur).unwrap_or(0)),
            scroll,
            menu,
            main: false,
        };
        let shown = table.show(ui, |ui, i, cells, r| {
            let id = types[i];
            let on = only == Some(id);
            type_row(ui, tree, id, color(colors[id as usize]), on, cells, r);
            if r.clicked() || r.secondary_clicked() {
                clicked = Some(id);
            }
            if r.double_clicked() {
                todo.push(Do::FilesOf(id));
            } else if r.clicked() {
                todo.push(Do::Only(if on { None } else { Some(id) }));
            }
            context_menu(r, |ui| type_menu(ui, todo, id));
        });
        self.type_list = Some(shown.list);
        self.type_cur = clicked.unwrap_or(self.type_cur);
        if let Some(sorted) = shown.sorted {
            (self.types_sorted, self.type_moved.0) = (sorted, true);
            self.sort_types();
        }
    }

    // ---- map

    /// The folders from the root to the one on the map, each to click.
    fn way(&mut self, ui: &mut Ui, tree: &Tree) {
        let p = pal(ui);
        ui.spacing_mut().item_spacing.x = step::XS;
        let mut way = tree.above(self.tiles.root);
        way.push(self.tiles.root);
        let last = way.len() - 1;
        let size = body(ui) - 1.0;
        let name = |i: usize| match name_of(tree, way[i]) {
            n if i == last => title(n, size),
            n => RichText::new(n).size(size),
        };
        let sign = || RichText::new(icon::CARET_RIGHT).font(icons(8.0)).color(p.weak);
        let before = width(ui, sign()) + 2.0 * ui.spacing().item_spacing.x;
        // the folder on the map matters most: what does not fit is missing at the beginning
        let (mut first, mut room) = (last, ui.available_width() - before);
        let mut rest = room - width(ui, name(last));
        while first > 0 && rest > 60.0 {
            first -= 1;
            room = rest - before;
            rest = room - width(ui, name(first));
        }
        for (i, &id) in way.iter().enumerate().skip(first) {
            if i > 0 {
                ui.label(sign());
            }
            let room = if i == first { room } else { f32::INFINITY };
            if i == last {
                cut(ui, room, |ui| ui.label(name(i)));
            } else if cut(ui, room, |ui| ui.link(name(i))).clicked() {
                self.todo.push(Do::Zoom(id));
            }
        }
    }

    fn map(&mut self, ui: &mut Ui, tree: &Arc<Tree>) {
        ui.horizontal(|ui| self.way(ui, tree));
        let (area, r) = ui.allocate_exact_size(ui.available_size().max(vec2(1.0, 1.0)), Sense::CLICK);
        let about = t("Kachelkarte, zeigt dasselbe wie die Liste", "Tile map, shows the same as the list");
        r.widget_info(|| WidgetInfo::labeled(Role::Image, true, about));
        let scale = ui.ctx().pixels_per_point();
        let size = [(area.width() * scale).round() as usize, (area.height() * scale).round() as usize];
        self.make_map(ui.ctx(), size, scale, ui.visuals().dark_mode);
        self.find_chosen_tiles();
        let Some(tex) = &self.tiles.tex else { return };
        let map = &self.tiles.map;
        let (kx, ky) = (area.width() / map.size[0].max(1) as f32, area.height() / map.size[1].max(1) as f32);
        let place = |t: [i32; 4]| {
            Rect::from_min_max(
                area.min + vec2(t[0] as f32 * kx, t[1] as f32 * ky),
                area.min + vec2(t[2] as f32 * kx, t[3] as f32 * ky),
            )
        };
        let paint = ui.painter().with_clip_rect(area);
        paint.image(tex.id(), area, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        let ink = ui.visuals().text_color();
        for &(id, tile) in &map.heads {
            let line = place(tile);
            let name = format!("{}  {}", name_of(tree, id), bytes(tree.node(id).alloc));
            let job = short(name, FontId::proportional(11.5), ink, line.width() - 8.0);
            let g = ui.fonts_mut(|f| f.layout_job(job));
            paint.galley(pos2(line.left() + 5.0, line.center().y - g.size().y / 2.0), g, ink);
        }
        for &tile in &self.tiles.chosen.1 {
            let tile = place(tile).expand(0.5);
            // look: on the colours of the map
            paint.rect_stroke(tile, 0.0, Stroke::new(3.5, Color32::from_black_alpha(200)), StrokeKind::Inside);
            // look: on the colours of the map
            paint.rect_stroke(tile, 0.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Inside);
        }
        let under = r.hover_pos().and_then(|m| map.at((m.x - area.left()) / kx, (m.y - area.top()) / ky));
        let under = under.filter(|&id| id == FREE || !tree.node(id).is(GONE));
        if let Some(tile) = under.and_then(|id| map.tiles.iter().find(|t| t.0 == id)) {
            // look: on the colours of the map
            paint.rect_stroke(place(tile.1), 0.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
        }
        self.map_clicks(ui, tree, r, under);
    }

    /// Of very many only some, each would be a frame of its own.
    fn find_chosen_tiles(&mut self) {
        if self.tiles.chosen.0 != self.sel.version {
            let on = |id: u32| id != self.tiles.shown.root && self.sel.ids.contains(&id);
            let tiles = self.tiles.map.tiles.iter().filter(|t| on(t.0)).map(|t| t.1);
            self.tiles.chosen = (self.sel.version, tiles.take(500).collect());
        }
    }

    fn map_clicks(&mut self, ui: &Ui, tree: &Arc<Tree>, mut r: Response, under: Option<u32>) {
        if let Some(id) = under {
            r = r.on_hover_text_at_pointer(self.label_of(tree, id));
        }
        if under == Some(FREE) {
            return;
        }
        if let Some(id) = under {
            let m = ui.input(|i| i.modifiers);
            if r.double_clicked() {
                self.todo.push(Do::Zoom(id));
            } else if r.clicked() {
                self.todo.push(if m.command { Do::Pick(id, m) } else { Do::Show(id) });
            } else if r.secondary_clicked() && !self.sel.ids.contains(&id) {
                self.todo.push(Do::Show(id));
            }
        }
        // also while the mouse is over the menu itself and so over no tile, otherwise it would close at once
        let cur = self.sel.cur;
        if cur != NONE {
            let mut rows =
                Rows { session: &self.session, tree, sel: &self.sel, colors: &self.colors, todo: &mut self.todo };
            context_menu(&r, |ui| rows.entry(ui, cur, false));
        }
    }

    // ---- questions and messages

    pub(crate) fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(m) = self.message.take() {
            self.message = (!was_read(ctx, &m)).then_some(m);
            return;
        }
        let (Some(q), Some(tree)) = (self.session.question().cloned(), self.session.tree().cloned()) else { return };
        // one that needs no answer is not shown either
        if self.todo.iter().any(|a| matches!(a, Do::Answer(_))) {
            return;
        }
        self.ask(ctx, &q, &tree);
    }

    fn ask(&mut self, ctx: &egui::Context, q: &Question, tree: &Tree) {
        let for_good = q.way == Way::ForGood;
        let head = if for_good {
            format!("{}  {}", icon::WARNING, t("Endgültig löschen?", "Delete for good?"))
        } else {
            format!("{}  {}", icon::TRASH, t("In den Papierkorb verschieben?", "Move to the recycle bin?"))
        };
        let before = self.settings.ask_bin;
        let r = egui_look::dialog(ctx, &head, 500.0, |ui| {
            let p = pal(ui);
            ui.label(title(format!("{} · {}", bytes(q.bytes), files(q.files)), Self::text_size(ui)));
            what_goes_and_stays(ui, tree, q);
            if for_good {
                let text = t("Das lässt sich nicht rückgängig machen.", "This cannot be undone.");
                ui.label(RichText::new(text).color(p.danger));
            } else {
                let mut never = !self.settings.ask_bin;
                ui.checkbox(
                    &mut never,
                    t("Beim Papierkorb nicht mehr nachfragen", "Do not ask again for the recycle bin"),
                );
                self.settings.ask_bin = !never;
            }
            egui_look::buttons(ui, |ui| yes_or_no(ui, for_good))
        });
        if r.inner.is_some() || r.should_close() {
            let yes = r.inner == Some(true);
            // whoever says no has not decided anything for the next time either
            if yes && before != self.settings.ask_bin {
                self.actions.push(Action::Save);
            } else {
                self.settings.ask_bin = before;
            }
            self.todo.push(Do::Answer(yes));
        }
    }
}

/// A folder within a text, short enough for a button.
fn quoted(tree: &Tree, id: u32) -> String {
    let name = name_of(tree, id);
    let short = if name.chars().count() > 20 { name.chars().take(19).chain(['…']).collect() } else { name };
    format!("{}{short}{}", t("„", "“"), t("“", "”"))
}

/// Where duplicates are looked for.
fn place(tree: &Tree, id: u32) -> String {
    if id == tree.root { t("Überall", "Everywhere").into() } else { format!("In {}", quoted(tree, id)) }
}

fn type_row(ui: &Ui, tree: &Tree, id: u32, dot: Color32, on: bool, cells: &[Rect], r: &Response) {
    let (e, name) = (&tree.exts[id as usize], ext_name(tree, id));
    let share = e.alloc as f64 / tree.node(tree.root).alloc.max(1) as f64;
    say(r, Role::Row, on, || format!("{name}, {}, {}, {}", bytes(e.alloc), percent(share), files(e.files as u64)));
    paint_row(ui, r, on, false);
    let c = cells[0];
    swatch(ui, pos2(c.left() + 13.0, c.center().y), dot);
    text(ui, c, c.left() + 26.0, &name, pal(ui).text);
    if let Some(&c) = cells.get(1) {
        share_cell(ui, c, share);
    }
    let ink = if on { pal(ui).text } else { pal(ui).weak };
    for (c, s) in cells.iter().skip(2).zip([bytes(e.alloc), count(e.files as u64)]) {
        number(ui, *c, s, ink);
    }
}

fn type_menu(ui: &mut Ui, todo: &mut Vec<Do>, id: u32) {
    if item(ui, true, t("Auf der Karte hervorheben", "Highlight on the map"), "") {
        todo.push(Do::Only(Some(id)));
    }
    if item(ui, true, t("Diese Dateien auflisten", "List these files"), "") {
        todo.push(Do::FilesOf(id));
    }
}

/// Which duplicates to choose, to move them to the recycle bin then.
fn mark_menu(ui: &mut Ui, todo: &mut Vec<Do>, tree: &Tree, folders: &[dups::Spare]) {
    let mut line = |ui: &mut Ui, name: &str, sum: &str, which: Which| {
        if item(ui, true, name, sum) {
            todo.push(Do::Mark(which));
        }
    };
    line(ui, t("Alle bis auf die neueste", "All but the newest"), "", Which::ButNewest);
    line(ui, t("Alle bis auf die älteste", "All but the oldest"), "", Which::ButOldest);
    if folders.is_empty() {
        return;
    }
    ui.separator();
    let head =
        t("In einem Ordner, wenn es anderswo eine Kopie gibt:", "In one folder, where there is a copy elsewhere:");
    ui.label(weak(ui, head));
    ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
        for s in folders.iter().take(50) {
            let path = tree.path_of(s.folder);
            let below = path_text(path.strip_prefix(&tree.path).unwrap_or(&path));
            let name = end_of(&below, |end| end.chars().count() <= 45);
            line(ui, &name, &format!("{} · {}", files(s.files), bytes(s.size)), Which::In(s.folder));
        }
    });
}

/// What the two sizes mean. They are far apart for compressed files and for those that are only in a cloud.
fn allocated() -> &'static str {
    t("So viel Platz ist belegt, so viel wird beim Löschen frei", "So much is taken up, so much is free after deleting")
}

fn content() -> &'static str {
    t("So groß ist der Inhalt", "So large is the content")
}

/// Shows a message. True when it can go.
fn was_read(ctx: &egui::Context, m: &Message) -> bool {
    let sign = if m.bad { icon::WARNING } else { icon::INFO };
    let r = egui_look::dialog(ctx, &format!("{sign}  {}", m.title), 500.0, |ui| {
        ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for l in &m.lines {
                ui.add(egui::Label::new(l).wrap().selectable(true));
            }
        });
        egui_look::buttons(ui, |ui| egui_look::main_button(ui, "OK").clicked())
    });
    r.inner || r.should_close()
}

/// The buttons below the question.
fn yes_or_no(ui: &mut Ui, for_good: bool) -> Option<bool> {
    let go = if for_good {
        egui_look::danger_button(ui, t("Endgültig löschen", "Delete for good"))
    } else {
        egui_look::main_button(ui, t("In den Papierkorb", "Move to the recycle bin"))
    };
    let no = egui_look::button(ui, t("Abbrechen", "Cancel"));
    go.clicked().then_some(true).or(no.clicked().then_some(false))
}

/// What the person must know before saying yes.
fn what_goes_and_stays(ui: &mut Ui, tree: &Tree, q: &Question) {
    let (p, warnings) = (pal(ui), q.warnings());
    // each that stays takes its room from the list, or the buttons would not be seen in a small window
    what_goes(ui, tree, &q.ids, 180.0 - 26.0 * (q.stays.len().min(5) + warnings.len()).min(6) as f32);
    for (id, why) in q.stays.iter().take(5) {
        let path = path_text(&tree.path_of(*id));
        let room = ui.available_width();
        let whole = |end: &str| format!("{} {end}. {why}", t("Bleibt stehen:", "Stays:"));
        let text = whole(&end_of(&path, |end| width(ui, whole(end)) <= room));
        ui.label(RichText::new(text).color(p.warn)).on_hover_text(path);
    }
    if q.stays.len() > 5 {
        let more = count(q.stays.len() as u64 - 5);
        ui.label(RichText::new(format!("… {} {more}", t("und weitere:", "and more:"))).color(p.warn));
    }
    for (text, bad) in warnings {
        let (sign, ink) = if bad { (icon::WARNING, p.danger) } else { (icon::INFO, p.text) };
        ui.label(RichText::new(format!("{sign}  {text}")).color(ink));
    }
}

fn what_goes(ui: &mut Ui, tree: &Tree, list: &[u32], high: f32) {
    egui_look::card(ui, |ui| {
        let part = ScrollArea::vertical().max_height(high).min_scrolled_height(0.0);
        part.auto_shrink([false, true]).show(ui, |ui| {
            for &i in list.iter().take(100) {
                ui.horizontal(|ui| path_and_size(ui, &path_text(&tree.path_of(i)), tree.node(i).alloc));
            }
            if list.len() > 100 {
                ui.label(format!("… {} {}", t("und weitere:", "and more:"), count(list.len() as u64 - 100)));
            }
        });
    });
}

/// The path without as many folders at its beginning as it takes to fit. The name always stays.
fn end_of(path: &str, fits: impl Fn(&str) -> bool) -> String {
    let ends: Vec<String> =
        path.match_indices(std::path::is_separator).map(|(at, _)| format!("…{}", &path[at..])).collect();
    if ends.is_empty() || fits(path) {
        return path.into();
    }
    ends[ends.partition_point(|end| !fits(end)).min(ends.len() - 1)].clone()
}

fn path_and_size(ui: &mut Ui, path: &str, size: u64) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(weak(ui, bytes(size)));
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let room = ui.available_width();
            let end = end_of(path, |end| width(ui, end) <= room);
            // a name that is too long goes on in the next line
            ui.add(egui::Label::new(end).wrap()).on_hover_text(path);
        });
    });
}

fn ext_name(tree: &Tree, e: u32) -> String {
    let n = &tree.exts[e as usize].name;
    if n.is_empty() { t("(ohne Endung)", "(no ending)").into() } else { harmless(n) }
}

fn drive_name(d: &Drive) -> String {
    harmless(&d.name())
}

fn drive_card(ui: &mut Ui, d: &Drive) -> bool {
    let p = pal(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::click());
    let free = format!("{} {} {}", bytes(d.free), t("frei von", "free of"), bytes(d.total));
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}, {free}", drive_name(d))));
    let edge = if r.has_focus() {
        Stroke::new(2.0, p.accent)
    } else {
        Stroke::new(1.0, if r.hovered() { p.accent } else { p.line })
    };
    ui.painter().rect(rect, 8.0, if r.hovered() { p.hover } else { p.card }, edge, StrokeKind::Inside);
    let sign = if d.local { icon::HARD_DRIVE } else { icon::GLOBE };
    let at = pos2(rect.left() + 30.0, rect.center().y);
    ui.painter().text(at, Align2::CENTER_CENTER, sign, icons(24.0), p.accent);
    let inside = Rect::from_min_max(rect.min + vec2(58.0, step::S), rect.max - vec2(step::L, step::S));
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(inside));
    inner.spacing_mut().item_spacing.y = step::XS;
    inner.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(weak(ui, &free));
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let room = ui.available_width() - width(ui, &d.system) - step::S;
                cut(ui, room, |ui| ui.label(title(drive_name(d), 15.0)));
                ui.label(weak(ui, &d.system).small());
            });
        });
    });
    let wide = inner.available_width();
    usage_bar(&mut inner, vec2(wide, 8.0), d.used() as f32 / d.total.max(1) as f32, &free);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_give_way_to_the_name() {
        let end = |path: &str, most| end_of(path, |end| end.chars().count() <= most);
        assert_eq!(end("/ab/cd/ef", 9), "/ab/cd/ef");
        assert_eq!([8, 6, 3, 1].map(|most| end("/ab/cd/ef", most)), ["…/cd/ef", "…/ef", "…/ef", "…/ef"]);
        assert_eq!(end("abcdef", 3), "abcdef");
    }
}
