//! How the view looks in the terminal.

use crate::{Kind, Message, Show, View, entry_name, folder_of};
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Cell, Clear, Padding, Paragraph, Row, Table};
use space::scan::Drive;
use space::search::{By, Order};
use space::text::{bytes, count, date, decimal, files, harmless, percent, t};
use space::tree::{CLOUD, DENIED, NONE, Tree};
use space::{Question, Way};
use std::ops::Range;
use std::sync::atomic::Ordering::Relaxed;

fn part(n: u64, of: u64) -> f64 {
    n as f64 / of.max(1) as f64
}

/// The filled and the empty part of a bar that is `width` cells wide.
pub fn bar(part: f64, width: usize) -> (String, String) {
    let eighths = (part.clamp(0.0, 1.0) * width as f64 * 8.0).round() as usize;
    let mut full = "█".repeat(eighths / 8);
    full += ["", "▏", "▎", "▍", "▌", "▋", "▊", "▉"][eighths % 8];
    (full, "░".repeat(width - eighths.div_ceil(8)))
}

fn bar_spans(part: f64, width: usize, color: Color) -> Vec<Span<'static>> {
    let (full, rest) = bar(part, width);
    vec![full.fg(color), rest.dim()]
}

/// A drive that is nearly full is red.
fn full_color(used: f64) -> Color {
    if used > 0.9 { Color::Red } else { Color::Cyan }
}

fn right(s: String) -> Cell<'static> {
    Line::from(s).right_aligned().into()
}

/// Whether the keys are at this row.
fn pointer(on: bool) -> Cell<'static> {
    if on { "▸".cyan().bold().into() } else { "".into() }
}

fn chosen(on: bool) -> Style {
    if on { Style::new().bold() } else { Style::new() }
}

/// So many cells it takes in the terminal: some letters take two.
fn cells(text: &str) -> usize {
    Span::raw(text).width()
}

/// As much of a text as fits into so many cells.
fn begin_of(chars: impl Iterator<Item = char>, most: usize) -> Vec<char> {
    let mut left = most;
    let fits = |c: &char| {
        let wide = cells(c.encode_utf8(&mut [0; 4]));
        left.checked_sub(wide).map(|rest| left = rest).is_some()
    };
    chars.take_while(fits).collect()
}

/// Of a long path the end says more than the beginning.
fn end_of(path: String, most: usize) -> String {
    if cells(&path) <= most {
        return path;
    }
    let end = begin_of(path.chars().rev(), most.saturating_sub(1));
    std::iter::once('…').chain(end.into_iter().rev()).collect()
}

/// A long name loses its middle: names in one folder often begin alike, and the ending says what it is.
fn middle_out(name: String, most: usize) -> String {
    if cells(&name) <= most {
        return name;
    }
    let room = most.saturating_sub(1);
    let begin: String = begin_of(name.chars(), room - room / 2).into_iter().collect();
    let end = end_of(name, most.saturating_sub(cells(&begin)));
    begin + &end
}

/// The text in lines of so many cells, broken between words where that is possible.
fn wrapped(text: &str, most: usize) -> Vec<String> {
    let most = most.max(1);
    let mut lines = vec![String::new()];
    for word in text.split_inclusive(' ') {
        let line = lines.last_mut().unwrap();
        if cells(line) + cells(word.trim_end()) <= most {
            line.push_str(word);
            continue;
        }
        let mut rest: Vec<char> = word.chars().collect();
        if !line.is_empty() {
            lines.push(String::new());
        }
        while cells(&String::from_iter(&rest)) > most {
            let part = begin_of(rest.iter().copied(), most);
            let long = part.len().max(1);
            *lines.last_mut().unwrap() = rest.drain(..long).collect();
            lines.push(String::new());
        }
        lines.last_mut().unwrap().extend(rest);
    }
    lines
}

/// One line of these parts. Those with the highest number give way first when not all fit; 0 stays.
fn fitting(mut parts: Vec<(Span<'static>, u8)>, width: usize) -> Line<'static> {
    while parts.iter().map(|p| p.0.width()).sum::<usize>() > width
        && let Some((least, _)) = parts.iter().enumerate().max_by_key(|(_, p)| p.1).filter(|(_, p)| p.1 > 0)
    {
        parts.remove(least);
    }
    Line::from(parts.into_iter().map(|p| p.0).collect::<Vec<_>>())
}

impl View {
    /// Draws the view into `area`: where one is, a line about it, the list, and at the bottom the keys.
    pub fn draw(&mut self, f: &mut Frame, area: Rect) {
        self.collect();
        self.paint(f, area);
    }

    /// Draws what is known by now, without asking the other threads for more.
    pub(crate) fn paint(&mut self, f: &mut Frame, area: Rect) {
        let rows = [Constraint::Length(1), Constraint::Length(2), Constraint::Min(0), Constraint::Length(1)];
        let [head, info, body, foot] = Layout::vertical(rows).areas(area);
        let titled = self.session.tree().is_some() && body.height > 3;
        self.high = body.height as usize - usize::from(titled);
        // what stands on the right gives way when both do not fit
        let beside = |f: &mut Frame, area: Rect, left: Line<'static>, right: String| {
            let right = Line::from(right).dim().right_aligned();
            if left.width() + right.width() < area.width as usize {
                f.render_widget(right, area);
            }
            f.render_widget(left, area);
        };
        let place = self.place();
        let keys = self.keys_line((foot.width as usize).saturating_sub(place.chars().count() + 1));
        beside(f, foot, keys, place);
        if self.session.reading().is_some_and(|(_, all)| all) {
            return self.progress(f, area.intersection(Rect { height: area.height.saturating_sub(1), ..area }));
        }
        beside(f, head, self.head(head.width as usize), self.sum());
        f.render_widget(self.info(info.width as usize), info);
        // the chosen row must be seen
        self.top = self.top.min(self.at).max((self.at + 1).saturating_sub(self.high.max(1)));
        let shown = self.top..(self.top + self.high).min(self.len());
        match self.session.tree().cloned() {
            Some(tree) if self.show == Show::Dups => self.dup_rows(f, body, &tree, shown, titled),
            Some(tree) => self.entries(f, body, &tree, shown, titled),
            None => self.drive_rows(f, body, shown),
        }
        if let (Some(tree), Some(q)) = (self.session.tree(), self.session.question()) {
            self.seen = question(f, area, tree, q);
        }
        if let Some(m) = &mut self.message {
            message(f, area, m);
        }
    }

    fn head(&self, width: usize) -> Line<'static> {
        let Some(tree) = self.session.tree() else { return t("Welches Laufwerk?", "Which drive?").bold().into() };
        // the lists of files are about everything that was read
        let dir = if self.show == Show::Folders { self.dir } else { tree.root };
        let path = harmless(&tree.path_of(dir).display().to_string());
        end_of(path, width).bold().into()
    }

    /// "620.000 Dateien · 930,0 GB · 2,2 s"
    fn sum(&self) -> String {
        let Some(tree) = self.session.tree() else { return String::new() };
        let n = tree.node(tree.root);
        let took = decimal(self.session.how().0.as_secs_f64(), 1);
        format!("{} · {} · {took} s", files(n.files as u64), bytes(n.alloc))
    }

    /// Which row of how many.
    fn place(&self) -> String {
        if self.len() == 0 {
            String::new()
        } else {
            format!("{}/{}", count(self.at as u64 + 1), count(self.len() as u64))
        }
    }

    /// The keys. What people need least, with the highest number, gives way first when not all fit.
    fn keys_line(&self, room: usize) -> Line<'static> {
        let list = |show, name| if self.show == show { t("Ordner", "folders") } else { name };
        let mut keys: Vec<(&str, &str, u8)> = if self.message.is_some() {
            vec![("Esc", t("schließen", "close"), 0), ("↑↓", t("blättern", "scroll"), 0)]
        } else if self.session.question().is_some() {
            vec![]
        } else if self.session.reading().is_some() {
            vec![("Esc", t("abbrechen", "stop"), 0)]
        } else if self.typing {
            vec![("Enter", t("fertig", "done"), 0), ("*?", t("Platzhalter", "wildcards"), 0)]
        } else if self.session.tree().is_none() {
            vec![
                ("↑↓", t("wählen", "choose"), 1),
                ("Enter", t("einlesen", "read"), 0),
                ("g", t("Ordner angeben", "name a folder"), 0),
            ]
        } else {
            let mut keys = vec![
                ("↑↓←→", t("bewegen", "move"), 9),
                ("/", t("suchen", "search"), 1),
                ("f", list(Show::Files, t("Dateien", "files")), 1),
                ("u", list(Show::Dups, t("Duplikate", "duplicates")), 1),
                (t("Entf", "Del"), t("Papierkorb", "recycle bin"), 0),
                (t("⇧Entf", "⇧Del"), t("löschen", "delete"), 3),
                ("t", t("sortieren", "sort"), 5),
                ("r", t("neu", "again"), 6),
                ("o", t("öffnen", "open"), 7),
                ("e", t("zeigen", "show"), 7),
                ("c", t("Pfad kopieren", "copy path"), 8),
                ("?", if self.own_help { t("Hilfe", "help") } else { t("alle Tasten", "all keys") }, 0),
            ];
            let mark = self.rows.get(self.at).and_then(|&id| self.session.mark(id));
            if mark.is_some() {
                keys.insert(1, ("m", t("zum Fund", "to what was found"), 0));
            }
            if self.show == Show::Dups {
                let marks = [
                    (t("Leer", "Space"), t("markieren", "mark"), 1),
                    ("a", t("alle bis auf die neueste", "all but the newest"), 2),
                ];
                keys.splice(1..3, marks);
            }
            keys
        };
        let width = |keys: &[(&str, &str, u8)]| {
            keys.iter().map(|k| k.0.chars().count() + k.1.chars().count() + 3).sum::<usize>()
        };
        while width(&keys) > room
            && let Some((least, _)) = keys.iter().enumerate().max_by_key(|(_, k)| k.2).filter(|(_, k)| k.2 > 0)
        {
            keys.remove(least);
        }
        let mut l = Line::default();
        for (key, what, _) in keys {
            l.push_span(key.to_string().cyan());
            l.push_span(format!(" {what}  "));
        }
        l
    }

    /// Above the list: a message, the search, or how full the drive is.
    pub(crate) fn info(&self, width: usize) -> Text<'static> {
        if let Some((way, at, of)) = self.session.deleting() {
            let checking = self.session.is_checking();
            let what = match way {
                _ if checking => t("Kopien werden geprüft …", "Copies are being checked …"),
                Way::ForGood => t("Wird gelöscht …", "Being deleted …"),
                Way::Bin => t("Kommt in den Papierkorb …", "Goes into the recycle bin …"),
            };
            let number = if checking { String::new() } else { format!("  {at}/{of}") };
            let how_far = format!("{number}  Esc {}", t("bricht ab", "stops"));
            if cells(what) + cells(&how_far) > width {
                return Text::from(vec![what.yellow().into(), how_far.dim().into()]);
            }
            return Line::from(vec![what.yellow(), how_far.dim()]).into();
        }
        if let Some((job, _)) = self.session.reading() {
            let so_far = files(job.p.files.load(Relaxed) as u64);
            return format!("{} {so_far}", t("Wird neu eingelesen:", "Reading again:")).yellow().into();
        }
        let note = wrapped(&harmless(&self.note), width);
        let Some(tree) = self.session.tree().filter(|_| note.len() == 1) else {
            return note.into_iter().map(|l| Line::from(l.green())).collect();
        };
        let first = match self.show {
            _ if !self.note.is_empty() => harmless(&self.note).green().into(),
            Show::Dups => self.info_dups(width),
            Show::Files => self.info_files(width),
            Show::Folders => self.info_drive(width),
        };
        Text::from(vec![first, self.about(tree, width)])
    }

    /// All about the row the keys are at: in the list there is not always room for it.
    fn about(&self, tree: &Tree, width: usize) -> Line<'static> {
        let Some(&id) = self.rows.get(self.at) else { return Line::default() };
        let mut line = Line::default();
        let below = self.session.marks_below(id).map(|(text, sum)| (t("Darin: ", "Inside: "), text, sum));
        let own = self.session.mark(id).map(|m| ("", &*m.text, m.bytes));
        if let Some((inside, text, sum)) = own.or(below) {
            line.push_span(format!("{inside}{}, {}  ", harmless(text), bytes(sum)).green());
        }
        if tree.node(id).is(CLOUD) {
            line.push_span(t("Cloud, Löschen gilt überall  ", "Cloud, deleting works everywhere  ").yellow());
        }
        if tree.node(id).is(DENIED) {
            line.push_span(t("Kein Zugriff  ", "No access  ").yellow());
        }
        let path = harmless(&tree.path_of(id).display().to_string());
        let room = width.saturating_sub(line.width());
        line.push_span(end_of(path, room).dim());
        line
    }

    fn info_drive(&self, width: usize) -> Line<'static> {
        let Some(d) = self.session.drive() else { return Line::default() };
        let used = part(d.used(), d.total);
        let text = format!("  {} {} {}", bytes(d.free), t("frei von", "free of"), bytes(d.total));
        let lost = self.session.hidden();
        let (long, short) = (
            t("nicht lesbar, nur mit Administratorrechten", "not readable without administrator rights"),
            t("nicht lesbar", "not readable"),
        );
        let hint = |what: &str| if lost > 0 { format!("  {} {what}", bytes(lost)) } else { String::new() };
        let rest = width.saturating_sub(cells(&text));
        let lost = if cells(&hint(long)) + 20 <= rest { hint(long) } else { hint(short) };
        let mut l = Line::from(bar_spans(used, rest.saturating_sub(cells(&lost)).min(60), full_color(used)));
        l.push_span(text.dim());
        l.push_span(lost.yellow());
        l
    }

    fn info_files(&self, width: usize) -> Line<'static> {
        let what = if self.query.is_empty() && !self.typing {
            if self.files_order == Order::default() {
                t("Größte Dateien", "Largest files").bold()
            } else {
                t("Alle Dateien", "All files").bold()
            }
        } else {
            format!("/{}", self.query).bold()
        };
        let cursor = if self.typing { "▏" } else { "" };
        let found = format!("   {}", files(self.found.0 as u64)).dim();
        let sum = format!(" · {}", bytes(self.found.1)).dim();
        fitting(vec![(what, 0), (cursor.cyan(), 0), (found, 1), (sum, 2)], width)
    }

    fn info_dups(&self, width: usize) -> Line<'static> {
        if let Some(p) = self.session.comparing() {
            let (read, total) = (p.read.load(Relaxed), p.total.load(Relaxed));
            let of = format!(" {} {}", t("von", "of"), bytes(total));
            let text = |of: &str| format!("  {}{of}  Esc {}", bytes(read), t("bricht ab", "stops"));
            let text = if cells(&text(&of)) <= width { text(&of) } else { text("") };
            let room = width.saturating_sub(cells(&text)).min(40);
            let mut l = Line::from(bar_spans(part(read, total).min(1.0), room, Color::Cyan));
            l.push_span(text.dim());
            return l;
        }
        if let Some(tree) = self.session.tree().filter(|_| !self.marked.is_empty()) {
            let sum = self.marked.iter().map(|&i| tree.node(i).alloc).fold(0, u64::saturating_add);
            let marked = count(self.marked.len() as u64);
            return format!("{marked} {} · {}", t("markiert", "marked"), bytes(sum)).yellow().bold().into();
        }
        let groups = self.session.groups().unwrap_or_default();
        let spare = groups.iter().map(|g| g.spare()).fold(0, u64::saturating_add);
        let text = format!("{} {}", bytes(spare), t("lassen sich sparen", "can be saved"));
        let least = format!("   {} {}", t("Dateien ab", "files from"), bytes(self.dup_least));
        let head = format!("{}   ", t("Gleicher Inhalt", "Same content")).bold();
        fitting(vec![(head, 1), (text.into(), 0), (least.dim(), 2)], width)
    }

    fn progress(&self, f: &mut Frame, area: Rect) {
        let Some((job, _)) = self.session.reading() else { return };
        let (p, found) = (&job.p, job.p.bytes.load(Relaxed));
        // only the file table knows how much is still to come; otherwise what is used on the drive says it
        let table = p.done.load(Relaxed) as f64 / 1000.0;
        let used = self.session.drives.iter().find(|d| d.path == job.path).map_or(0, Drive::used);
        let done = if table > 0.0 || used == 0 { table } else { part(found, used).min(0.99) };
        let since = decimal(job.since.elapsed().as_secs_f64(), 1);
        let mut lines = vec![
            Line::from(harmless(&job.path.display().to_string()).bold()),
            Line::default(),
            Line::from(format!("{} · {} · {since} s", files(p.files.load(Relaxed) as u64), bytes(found))),
        ];
        if done > 0.0 {
            let width = (area.width as usize).min(48);
            lines.splice(2..2, [Line::from(bar_spans(done, width, Color::Cyan)), Line::default()]);
        }
        let high = (lines.len() as u16).min(area.height);
        let middle = Rect { y: area.y + (area.height - high) / 2, height: high, ..area };
        f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), middle);
    }

    // ---- lists

    /// The name of an entry: yellow when denied, blue for a folder, in front of it what of it can go, and in the list of
    /// files the folder it lies in. What does not fit into so many cells ends with "…".
    fn entry_line(&self, tree: &Tree, id: u32, width: usize) -> Line<'static> {
        let n = tree.node(id);
        let mut line = Line::default();
        if let Some(mark) = self.session.mark(id) {
            line.push_span(format!("[{}] ", bytes(mark.bytes)).green());
        } else if let Some((_, sum)) = self.session.marks_below(id) {
            line.push_span(format!("[{}] ", bytes(sum)).dim());
        }
        let room = width.saturating_sub(line.width());
        let folder = if self.show == Show::Folders { String::new() } else { folder_of(tree, id) };
        // the two share the room, and what one of them leaves is for the other
        let for_folder = if folder.is_empty() { 0 } else { cells(&folder) + 2 };
        let (name, mut signs) = entry_name(tree, id);
        let for_name = room.saturating_sub(for_folder).max(room * 3 / 5);
        // too little of the name would be left; the colour and the line above the list say it too
        if cells(&name).min(8) + cells(&signs) > for_name {
            signs.clear();
        }
        let name = middle_out(name, for_name.saturating_sub(cells(&signs))) + &signs;
        let left = room.saturating_sub(cells(&name) + 2);
        line.push_span(if n.is(DENIED) {
            name.yellow()
        } else if n.is_dir() {
            name.blue().bold()
        } else {
            name.into()
        });
        if !folder.is_empty() && left > 1 {
            line.push_span(format!("  {}", end_of(folder, left)).dim());
        }
        line
    }

    /// The heads of the columns, with an arrow at the one that is sorted by.
    fn heads<const N: usize>(&self, cols: [(&'static str, Option<By>); N], name: usize) -> Row<'static> {
        let Order { by, up } = self.order();
        Row::new(cols.into_iter().enumerate().map(move |(i, (title, of))| {
            let sorted = of == Some(by);
            let text = if sorted { format!("{title} {}", if up { "▲" } else { "▼" }) } else { title.into() };
            let line = Line::from(if sorted { text.bold() } else { text.dim() });
            Cell::from(if i == name { line } else { line.right_aligned() })
        }))
    }

    /// Those of all columns but the name: sign, number of files, date, size, bar and share. The names need the room most:
    /// first the date and the number of files give way, then the bar; but what the list is sorted by is there.
    fn widths(&self, width: u16) -> [usize; 6] {
        let (wide, by) = (width >= 100, self.order().by);
        let counts = self.show != Show::Files && (wide || by == By::Files);
        let dates = wide || by == By::Time;
        let bar = [(120, 20), (60, 10)].iter().find(|w| width >= w.0).map_or(0, |w| w.1);
        let share = if width < 60 && (counts || dates) { 0 } else { 7 };
        [1, if counts { 9 } else { 0 }, if dates { 10 } else { 0 }, 9, bar, share]
    }

    fn entries(&self, f: &mut Frame, area: Rect, tree: &Tree, shown: Range<usize>, titled: bool) {
        let by_file = self.show == Show::Files;
        if self.rows.is_empty() {
            let text = if by_file { t("Nichts gefunden", "Nothing found") } else { t("Leer", "Empty") };
            return f.render_widget(text.dim(), area);
        }
        let whole = tree.node(if by_file { tree.root } else { self.dir }).alloc;
        let widths = self.widths(area.width);
        // one cell between two columns
        let name = (area.width as usize).saturating_sub(widths.iter().sum::<usize>() + widths.len());
        let rows = shown.map(|i| {
            let id = self.rows[i];
            let n = tree.node(id);
            let share = part(n.alloc, whole);
            Row::new([
                pointer(i == self.at),
                Cell::from(self.entry_line(tree, id, name)),
                right(if n.is_dir() { count(n.files as u64) } else { String::new() }).dim(),
                right(date(n.mtime)).dim(),
                right(bytes(n.alloc)),
                Line::from(bar_spans(share, widths[4], Color::Cyan)).into(),
                right(percent(share)),
            ])
            .style(chosen(i == self.at))
        });
        let mut table = Table::new(rows, columns(&widths, 1, name));
        if titled {
            let cols = [
                ("", None),
                ("Name", Some(By::Name)),
                (t("Dateien", "Files"), Some(By::Files)),
                (t("Geändert", "Changed"), Some(By::Time)),
                (t("Belegt", "On disk"), Some(By::Alloc)),
                ("", None),
                (t("Anteil", "Share"), None),
            ];
            table = table.header(self.heads(cols, 1));
        }
        f.render_widget(table, area);
    }

    /// Files that are the same stand together, held by a bracket.
    fn dup_rows(&self, f: &mut Frame, area: Rect, tree: &Tree, shown: Range<usize>, titled: bool) {
        if self.rows.is_empty() {
            let none = t("Keine Duplikate gefunden", "No duplicates found");
            return f.render_widget(if self.session.comparing().is_some() { "…" } else { none }.dim(), area);
        }
        let group = |i: usize| self.group_of.get(i);
        let dates = area.width >= 100 || self.order().by == By::Time;
        let widths = [1, 1, 3, 5, 9, if dates { 10 } else { 0 }];
        let name = (area.width as usize).saturating_sub(widths.iter().sum::<usize>() + widths.len());
        let rows = shown.map(|i| {
            let id = self.rows[i];
            let n = tree.node(id);
            let (first, last) = (i == 0 || group(i - 1) != group(i), group(i + 1) != group(i));
            let bracket = match (first, last) {
                (true, _) => "┌",
                (_, true) => "└",
                _ => "│",
            };
            let same = group(i).filter(|_| first).and_then(|&g| self.session.groups()?.get(g));
            let (mut sign, mut line) = ("[ ]".dim(), self.entry_line(tree, id, name));
            if self.marked.contains(&id) {
                (sign, line) = ("[x]".yellow(), line.yellow());
            }
            Row::new([
                pointer(i == self.at),
                bracket.dim().into(),
                sign.into(),
                line.into(),
                right(same.map_or(String::new(), |g| format!("{} ×", g.ids.len()))),
                right(bytes(n.alloc)),
                right(date(n.mtime)).dim(),
            ])
            .style(chosen(i == self.at))
        });
        let mut table = Table::new(rows, columns(&widths, 3, name));
        if titled {
            let cols = [
                ("", None),
                ("", None),
                ("", None),
                ("Name", Some(By::Name)),
                ("", None),
                (t("Belegt", "On disk"), Some(By::Alloc)),
                (t("Geändert", "Changed"), Some(By::Time)),
            ];
            table = table.header(self.heads(cols, 3));
        }
        f.render_widget(table, area);
    }

    fn drive_rows(&self, f: &mut Frame, area: Rect, shown: Range<usize>) {
        if self.session.drives.is_empty() {
            let none = t("Kein Laufwerk gefunden", "No drive found");
            return f.render_widget(if self.session.is_listing() { "…" } else { none }.dim(), area);
        }
        let name = |d: &Drive| (harmless(&d.path.display().to_string()), harmless(&d.label));
        // which drive it is matters most: the bar gives way first
        let longest = self.session.drives.iter().map(|d| cells(&name(d).0) + 2 + cells(&name(d).1)).max().unwrap_or(0);
        let rest = (area.width as usize).saturating_sub(1 + 7 + 14 + 4);
        let bar_width = Some(rest.saturating_sub(longest).min(24)).filter(|&w| w >= 6).unwrap_or(0);
        let widths = [1, bar_width, 7, 14];
        let rows = shown.map(|i| {
            let d = &self.session.drives[i];
            let used = part(d.used(), d.total);
            let (path, label) = name(d);
            let path = end_of(path, rest - bar_width);
            let room = (rest - bar_width).saturating_sub(cells(&path) + 2);
            let label = if room > 1 { format!("  {}", middle_out(label, room)) } else { String::new() };
            Row::new([
                pointer(i == self.at),
                Line::from(vec![path.bold(), label.dim()]).into(),
                Line::from(bar_spans(used, bar_width, full_color(used))).into(),
                right(percent(used)),
                right(format!("{} {}", bytes(d.free), t("frei", "free"))).dim(),
            ])
            .style(chosen(i == self.at))
        });
        f.render_widget(Table::new(rows, columns(&widths, 1, rest - bar_width)), area);
    }
}

/// These widths, with that of the name put in at its place.
fn columns(widths: &[usize], at: usize, name: usize) -> Vec<Constraint> {
    let mut all = widths.to_vec();
    all.insert(at, name);
    all.into_iter().map(|w| Constraint::Length(w as u16)).collect()
}

/// A window in front of everything, as large as these lines need.
fn in_front(f: &mut Frame, all: Rect, title: &str, color: Color, lines: Vec<Line<'static>>) {
    let widest = lines.iter().map(Line::width).max().unwrap_or(0).max(cells(title) + 2).clamp(40, 100);
    let (width, high) = ((widest as u16 + 4).min(all.width), (lines.len() as u16 + 2).min(all.height));
    let x = all.x + (all.width - width) / 2;
    let area = Rect { x, y: all.y + (all.height - high) / 2, width, height: high };
    let frame = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(color))
        .padding(Padding::horizontal(1))
        .title(format!(" {} ", harmless(title)).bold());
    f.render_widget(Clear, area);
    f.render_widget(Paragraph::new(lines).block(frame), area);
}

/// So many cells a line in there has at most.
fn box_width(all: Rect) -> usize {
    (all.width as usize).min(100).saturating_sub(4)
}

fn message(f: &mut Frame, all: Rect, m: &mut Message) {
    let width = box_width(all);
    let line = |(kind, text): &(Kind, String)| {
        let (text, kind) = (harmless(text), *kind);
        let indent = if kind == Kind::Path { "  " } else { "" };
        let lines = wrapped(&text, width.saturating_sub(indent.len())).into_iter();
        lines.map(move |l| {
            let l = format!("{indent}{l}");
            Line::from(if kind == Kind::Why { l.yellow() } else { l.into() })
        })
    };
    let lines: Vec<Line> = m.lines.iter().flat_map(line).collect();
    // the keys at the bottom stay in sight
    let room = (all.height as usize).saturating_sub(3).max(1);
    m.top = m.top.min(lines.len().saturating_sub(room));
    let more = lines.len() > room;
    let title = if more {
        let last = (m.top + room).min(lines.len());
        let place = format!("  {}–{last}/{}", m.top + 1, lines.len());
        middle_out(m.title.clone(), width.saturating_sub(cells(&place))) + &place
    } else {
        m.title.clone()
    };
    let all = Rect { height: all.height.saturating_sub(1), ..all };
    in_front(f, all, &title, Color::Yellow, lines.into_iter().skip(m.top).take(room).collect());
}

/// The first of the names, each with its folder where there is room for that, and how many more there are. `None` when not
/// even one fits.
fn names(tree: &Tree, ids: &[u32], width: usize, room: usize) -> Option<Vec<Line<'static>>> {
    let more = |shown: usize| usize::from(ids.len() > shown);
    let whole = (1..=ids.len().min(3)).rev().find(|&n| 2 * n + more(n) <= room);
    if whole.is_none() && 1 + more(1) > room {
        return None;
    }
    let shown = whole.unwrap_or(1);
    let mut lines = Vec::new();
    for &i in ids.iter().take(shown) {
        let (name, signs) = entry_name(tree, i);
        lines.push(Line::from((middle_out(name, width.saturating_sub(cells(&signs))) + &signs).bold()));
        let parent = tree.node(i).parent;
        if parent != NONE && whole.is_some() {
            lines.push(Line::from(end_of(harmless(&tree.path_of(parent).display().to_string()), width)).dim());
        }
    }
    if ids.len() > shown {
        lines.push(format!("… {} {}", t("und weitere:", "and more:"), count((ids.len() - shown) as u64)).into());
    }
    Some(lines)
}

/// Says whether all that must be known before a yes is on the screen.
fn question(f: &mut Frame, all: Rect, tree: &Tree, q: &Question) -> bool {
    let (for_good, width) = (q.way == Way::ForGood, box_width(all));
    let mut text: Vec<Line> = Vec::new();
    let mut say = |s: String, style: Style| text.extend(wrapped(&s, width).into_iter().map(|l| Line::styled(l, style)));
    let (warn, bad) = (Style::new().yellow(), Style::new().red());
    say(format!("{} · {}", bytes(q.bytes), files(q.files)), Style::new());
    for (id, why) in q.stays.iter().take(3) {
        say(format!("{} {}. {}", t("Bleibt stehen:", "Stays:"), entry_name(tree, *id).0, harmless(why)), warn);
    }
    if q.stays.len() > 3 {
        say(format!("… {} {}", t("und weitere:", "and more:"), count(q.stays.len() as u64 - 3)), warn);
    }
    for (line, serious) in q.warnings() {
        say(line, if serious { bad.bold() } else { Style::new() });
    }
    if for_good {
        say(t("Das lässt sich nicht rückgängig machen.", "This cannot be undone.").into(), bad);
    } else {
        say(t("Umschalt+Entf löscht endgültig.", "Shift+Del deletes for good.").into(), Style::new().dim());
    }
    let yes = if for_good { t("j", "y") } else { "Enter" };
    text.push(vec![yes.cyan(), t(" ja   ", " yes   ").into(), "Esc".cyan(), t(" nein", " no").into()].into());
    let title = if for_good {
        t("Endgültig löschen?", "Delete for good?")
    } else {
        t("In den Papierkorb?", "Into the recycle bin?")
    };
    let room = (all.height as usize).saturating_sub(text.len() + 2);
    let fits = text.iter().all(|l| l.width() <= width) && cells(title) <= width;
    let Some(mut what) = names(tree, &q.ids, width, room).filter(|_| fits) else {
        let small = t(
            "Das Terminal ist zu klein für die Löschfrage. Bitte vergrößern. Esc bricht ab.",
            "The terminal is too small to ask about deleting. Please make it larger. Esc cancels.",
        );
        f.render_widget(Clear, all);
        let lines: Vec<Line> = wrapped(small, all.width as usize).into_iter().map(|l| l.red().bold().into()).collect();
        f.render_widget(Paragraph::new(lines), all);
        return false;
    };
    if what.len() < room {
        text.insert(text.len() - 1, Line::default());
    }
    what.extend(text);
    in_front(f, all, title, Color::Red, what);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_and_paths() {
        let whole = |p| {
            let (a, b) = bar(p, 4);
            a + &b
        };
        assert_eq!([whole(0.0), whole(0.5), whole(1.0), whole(7.0)], ["░░░░", "██░░", "████", "████"]);
        assert_eq!((whole(0.03125), whole(f64::NAN).chars().count()), ("▏░░░".into(), 4));
        assert_eq!((end_of("abc".into(), 3), end_of("abcd".into(), 3)), ("abc".into(), "…cd".into()));
        assert_eq!(
            [0, 1, 4, 5, 9].map(|n| middle_out("abcdefghi".into(), n)),
            ["…", "…", "ab…i", "ab…hi", "abcdefghi"]
        );
        // these take two cells each
        assert_eq!((end_of("写真写真".into(), 6), middle_out("写真写真".into(), 6)), ("…写真".into(), "写…真".into()));
        assert_eq!(
            wrapped("ein paar Worte, abcdefghijklm und Schluss", 9),
            ["ein paar ", "Worte, ", "abcdefghi", "jklm und ", "Schluss"]
        );
        assert_eq!(wrapped("写真写真", 3), ["写", "真", "写", "真"]);
        assert_eq!((wrapped("", 5), wrapped("ab", 0)), (vec![String::new()], vec!["a".into(), "b".into()]));
    }
}
