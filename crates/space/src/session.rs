//! What a view works on: reads, searches for duplicates and deletes by way of the program, and keeps the tree right
//! without reading everything again. `space-window` and `space-terminal` show the same session in their own way.

use crate::scan::{self, Drive, Found, What};
use crate::search::Order;
use crate::text::{bytes, count, t};
use crate::tree::{CLOUD, GONE, JUNCTION, Taken, Tree};
use crate::{background, dups, sys};
use files::Way;
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// What a person asked for and the program does. Afterwards it calls what stands beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Then [`Session::deleted`], always, also when nothing went.
    Delete { paths: Vec<PathBuf>, way: Way },
    /// End deleting early. What was not begun stays, and [`Session::deleted`] says so all the same.
    StopDelete,
    /// Open a file or folder with the program for it.
    Open(PathBuf),
    /// Show it in the file manager.
    Reveal(PathBuf),
    /// Show the window of the system about it. Only when [`Offers::properties`] says so.
    Properties(PathBuf),
    /// Put this into the clipboard: one path in each line.
    Copy(String),
    /// The sign with this `id` was clicked, see [`Mark`].
    Mark(u64),
    /// Let the person choose a folder, then [`Session::read`].
    PickFolder,
    /// Read this with administrator rights: with [`Session::read_elevated`], or by starting again with them. Only when
    /// [`Offers`] says so.
    Elevate(PathBuf),
    /// The settings of the view were changed: keep them.
    Save,
}

/// What the program can do besides. A view leaves out what is not offered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offers {
    pub properties: bool,
    /// [`Action::Elevate`] beside what could not be read.
    pub elevate: bool,
    /// [`Action::Elevate`] at once when a drive is chosen that needs it. When the person refuses: [`Session::read`].
    pub elevate_first: bool,
}

/// A sign at a folder or file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub path: PathBuf,
    /// What it says, e.g. "Kann gefahrlos weg".
    pub text: String,
    /// Shown beside the sign.
    pub bytes: u64,
    /// The program's own, comes back in [`Action::Mark`].
    pub id: u64,
}

/// What became of one path of [`Action::Delete`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub path: PathBuf,
    pub left: Left,
    /// Why something is left, in one sentence.
    pub why: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// It is gone with all that was in it.
    Nothing,
    /// Perhaps some of what is in it is gone. The folder is read again.
    Some,
    /// Nothing of it was touched.
    All,
}

/// Says for each of these entries why it must stay, or `None` when the person may delete it. Asked on a thread of its own
/// right before the question; nothing is deleted that this refuses.
pub type Stays = Arc<dyn Fn(&Tree, &[u32]) -> Vec<Option<String>> + Send + Sync>;

/// Brings back what went to the recycle bin from these places, and says for each why that did not work, if so. Called on a
/// thread of its own.
pub type Restore = Arc<dyn Fn(&[PathBuf]) -> Vec<Result<(), String>> + Send + Sync>;

/// Reads this with administrator rights the session does not have, such as by a helper that sends what it found (see
/// [`Found::send`]). Whether the system may ask the person for them is said as well; `None` when there are none, because of
/// a no or because nobody was to be asked. Called on a thread of its own. It should end soon after `Progress::stop` is set.
pub type Elevated = Arc<dyn Fn(&Path, &scan::Progress, bool) -> Option<Result<Found, String>> + Send + Sync>;

/// What is to be deleted once the person says yes.
#[derive(Clone, Debug)]
pub struct Question {
    pub way: Way,
    /// The largest first.
    pub ids: Vec<u32>,
    /// What stays, and why.
    pub stays: Vec<(u32, String)>,
    pub files: u64,
    pub bytes: u64,
    /// So much of `bytes` will still be taken up: these files have another name somewhere else.
    pub kept: u64,
    /// So many files and folders a cloud keeps. They go there as well, and from every other device.
    pub cloud: u64,
    /// So many groups of duplicates of which no file would be left.
    pub lost: usize,
}

impl Question {
    /// There is something in it that the person has to read, even when the recycle bin usually goes without asking.
    pub fn is_serious(&self) -> bool {
        !self.stays.is_empty() || self.lost > 0 || self.cloud > 0
    }

    /// What the person should know before saying yes, one line each, and whether it is about losing something.
    pub fn warnings(&self) -> Vec<(String, bool)> {
        let cloud = t(
            "Verschwindet auch in der Cloud und auf anderen Geräten:",
            "Also goes from the cloud and from other devices:",
        );
        let lost = t("Gruppen, von denen keine Datei übrig bleibt:", "Groups of which no file is left:");
        let kept = t("Bleibt belegt, die Dateien stehen noch woanders:", "Stays in use, the files are elsewhere too:");
        let all = [
            (self.cloud > 0, cloud, count(self.cloud), true),
            (self.lost > 0, lost, count(self.lost as u64), true),
            (self.kept > 0, kept, bytes(self.kept), false),
        ];
        all.into_iter().filter(|w| w.0).map(|(_, what, much, bad)| (format!("{what} {much}"), bad)).collect()
    }
}

/// What deleting or bringing back came to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// One sentence about what went or came back; empty when nothing did.
    pub done: String,
    /// What stayed and why, each with its path.
    pub problems: Vec<(String, PathBuf)>,
}

/// What [`Session::news`] brings.
#[derive(Clone, Debug)]
pub enum News {
    Drives,
    /// There is a tree, and another one than before.
    Read,
    /// The tree is the same, but some entries are `GONE`, new or have another size.
    Changed,
    /// This could not be read or done. Title and reason.
    Failed(String, String),
    Dups,
    /// [`Session::question`] waits for an answer. An empty list of `ids` only wants to be read.
    Asked,
    Deleted(Report),
    /// These entries came back from the recycle bin; what did not is in the report. After reading everything again nobody
    /// knows which entries they are now, and the list is empty.
    Restored(Vec<u32>, Report),
    /// This is what [`Session::go_to`] was to find.
    Found(u32),
}

/// A question on its way: the thread looks up what must stay.
type Asking = mpsc::Receiver<Question>;

struct Deleting {
    /// What the person said yes to.
    question: Question,
    /// The entries by their paths. None until the program is told to delete them.
    ids: HashMap<PathBuf, u32>,
    at: usize,
    of: usize,
    /// What the program was not even told to delete, and why.
    held: Vec<(String, PathBuf)>,
    /// Goes on before the program is told anything.
    check: Option<Check>,
    /// What came of it, until the program asks.
    ready: Option<Checked>,
    /// More duplicates are known since the question.
    old: bool,
    /// So many times the copies were looked at.
    looks: u8,
}

/// Looking at the copies that stay. Whoever drops it does not want to know any more.
struct Check {
    rx: mpsc::Receiver<Checked>,
    stop: Arc<AtomicBool>,
}

impl Drop for Check {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

/// What may go, with its paths, and what must stay after all, and why.
struct Checked {
    paths: Vec<PathBuf>,
    ids: Vec<u32>,
    held: Vec<(String, PathBuf)>,
    /// When the last answer was there. After a wait in vain that is one from the round without the silent ones, see
    /// `Look::at`. The first answer is older by as long as such a round takes: moments mostly, but many seconds for tens of
    /// thousands of copies on a slow drive.
    at: Instant,
}

/// A duplicate that is to stay, as it was when it was read.
struct Copy {
    path: PathBuf,
    size: u64,
    mtime: u32,
}

impl Copy {
    fn is_as_before(&self) -> bool {
        sys::size_and_time(&self.path) == Some((self.size, self.mtime))
    }
}

/// What went to the recycle bin at one time.
struct Binned {
    entries: Vec<(u32, PathBuf)>,
    /// What it takes to put them back into the tree. `None` when everything was read again since, so that the numbers mean
    /// nothing any more.
    taken: Option<(Taken, dups::Were)>,
}

/// For each entry why it did not come back, if so.
type Restored = Vec<Result<(), String>>;

/// Something to be done with the tree as soon as nobody else looks at it.
enum Change {
    Deleted(Vec<Outcome>),
    Restored(Binned, Restored),
    Replace(u32, Found),
    Remove(u32),
}

pub struct Session {
    pub drives: Vec<Drive>,
    pub offers: Offers,
    /// How the program brings back what it moved to the recycle bin. Without this the views offer no undoing.
    pub restore: Option<Restore>,
    /// How the program reads with administrator rights, for [`Session::read_elevated`].
    pub elevated: Option<Elevated>,
    drives_rx: Option<mpsc::Receiver<Vec<Drive>>>,
    tree: Option<Arc<Tree>>,
    by_table: bool,
    note: Option<String>,
    took: Duration,
    /// This program has administrator rights.
    admin: bool,
    /// The whole tree was read with them, here or by somebody else. What is missing now, they do not help with.
    full: bool,
    job: Option<(scan::Job, Option<u32>)>,
    /// Folders of the tree that are read again after this one.
    again: Vec<u32>,
    /// They are read again because something in them could not be deleted, which was said already.
    quiet: bool,
    /// The search that is going on, and the folder it looks in.
    dups: Option<(dups::Job, u32)>,
    known: dups::Known,
    /// The folder the groups that are shown were found in.
    searched: u32,
    /// How many folders could not be read.
    denied: usize,
    question: Option<Question>,
    asking: Option<Asking>,
    deleting: Option<Deleting>,
    /// The last one at the end.
    binned: Vec<Binned>,
    /// What is being brought back.
    back: Option<(mpsc::Receiver<Restored>, Binned)>,
    changes: Vec<Change>,
    /// Since when there are any.
    since: Option<Instant>,
    marks: Vec<Mark>,
    /// The entries they are at, and their places in `marks`.
    marked: HashMap<u32, usize>,
    /// The folders above them: what they say together, and the place of the first of them.
    above: HashMap<u32, (u64, usize)>,
    /// What `go_to` waits for.
    wanted: Option<PathBuf>,
    invented: Option<Found>,
    news: Vec<News>,
    stays: Stays,
    wake: Arc<dyn Fn() + Send + Sync>,
}

/// So long the tree is waited for before it is copied.
const PATIENCE: Duration = Duration::from_secs(1);
/// So long nobody may say anything about any of the copies that stay. A server that is gone does not answer, but a slow
/// drive with many of them does.
const LOOK: Duration = Duration::from_secs(10);
/// So long it counts what was seen of them, from `Checked::at` on. A window that is not shown, or a program that is busy,
/// comes later.
const FRESH: Duration = Duration::from_secs(1);
/// So many times they are looked at for one yes.
const LOOKS: u8 = 3;

impl Session {
    /// Reads nothing yet, not even which drives there are. `wake` is called from other threads when there may be `news`.
    pub fn new(stays: Stays, wake: impl Fn() + Send + Sync + 'static) -> Session {
        Session {
            drives: Vec::new(),
            offers: Offers::default(),
            restore: None,
            elevated: None,
            drives_rx: None,
            tree: None,
            by_table: false,
            note: None,
            took: Duration::ZERO,
            admin: sys::is_admin(),
            full: false,
            job: None,
            again: Vec::new(),
            quiet: false,
            dups: None,
            known: dups::Known::default(),
            searched: 0,
            denied: 0,
            question: None,
            asking: None,
            deleting: None,
            binned: Vec::new(),
            back: None,
            changes: Vec::new(),
            since: None,
            marks: Vec::new(),
            marked: HashMap::new(),
            above: HashMap::new(),
            wanted: None,
            invented: None,
            news: Vec::new(),
            stays,
            wake: Arc::new(wake),
        }
    }

    /// From now on it only shows this and never looks at the computer: for pictures and for trying out.
    pub fn invent(&mut self, drives: Vec<Drive>, tree: Tree, took: Duration) {
        (self.drives, self.took, self.drives_rx) = (drives, took, None);
        self.invented = Some(Found { tree, by_table: false, admin: false, note: None });
    }

    fn waker(&self) -> impl Fn() + Send + 'static {
        let wake = self.wake.clone();
        move || wake()
    }

    // ---- what there is

    pub fn tree(&self) -> Option<&Arc<Tree>> {
        self.tree.as_ref()
    }

    /// How long reading took, whether it came from the file table, and if not why that did not do although it was tried.
    pub fn how(&self) -> (Duration, bool, Option<&str>) {
        (self.took, self.by_table, self.note.as_deref())
    }

    /// The drive of the tree, when that is a whole one.
    pub fn drive(&self) -> Option<&Drive> {
        let tree = self.tree.as_ref()?;
        self.drives.iter().find(|d| d.path == tree.path)
    }

    /// What is used on the drive, but was found in no folder: what the person may not read.
    pub fn hidden(&self) -> u64 {
        let (Some(tree), Some(drive)) = (&self.tree, self.drive()) else { return 0 };
        let lost = drive.used().saturating_sub(tree.node(tree.root).alloc);
        if self.full || self.invented.is_some() || lost < drive.total / 100 { 0 } else { lost }
    }

    /// How many folders the system did not let us look into. What is in them is missing from every sum.
    pub fn denied(&self) -> usize {
        self.denied
    }

    /// Whether administrator rights could show more: the program can ask for them, and what is shown was read without.
    pub fn could_elevate(&self) -> bool {
        self.offers.elevate && !self.admin && !self.full && !self.is_far()
    }

    /// The tree is from another computer, where the rights of this one mean nothing.
    fn is_far(&self) -> bool {
        let Some(tree) = &self.tree else { return false };
        let around = self.drives.iter().filter(|d| tree.path.starts_with(&d.path));
        around.max_by_key(|d| d.path.as_os_str().len()).is_some_and(|d| !d.local)
            || (cfg!(windows) && tree.path.as_os_str().as_encoded_bytes().starts_with(br"\\"))
    }

    /// The reading that is going on, and whether all is read or only a part of the tree again.
    pub fn reading(&self) -> Option<(&scan::Job, bool)> {
        self.job.as_ref().map(|(job, into)| (job, into.is_none()))
    }

    /// The duplicates the last search found, without what went since.
    pub fn groups(&self) -> Option<&[dups::Group]> {
        self.known.shown.as_deref()
    }

    /// All files alike that were ever found in this tree, also those a later search did not look at. In some groups only one
    /// file is left. For a program that checks before deleting that a copy is still there.
    pub fn known(&self) -> impl Iterator<Item = &dups::Group> {
        self.known.all()
    }

    /// The search for duplicates that is going on.
    pub fn comparing(&self) -> Option<&dups::Progress> {
        self.dups.as_ref().map(|d| &*d.0.p)
    }

    /// The folder in which duplicates are looked for right now, or else the one `groups` were found in.
    pub fn searched(&self) -> u32 {
        self.dups.as_ref().map_or(self.searched, |d| d.1)
    }

    /// While something is being deleted: the way, how many are done and how many there are.
    pub fn deleting(&self) -> Option<(Way, usize, usize)> {
        self.deleting.as_ref().map(|d| (d.question.way, d.at, d.of))
    }

    /// While [`Session::deleting`]: the program was not told yet, as the copies that stay are looked at first.
    pub fn is_checking(&self) -> bool {
        self.deleting.as_ref().is_some_and(|d| d.check.is_some() || d.ready.is_some())
    }

    /// The entries that are being deleted, by the paths in [`Action::Delete`]. None before there is one.
    pub fn going(&self) -> impl Iterator<Item = (&Path, u32)> {
        self.deleting.iter().flat_map(|d| d.ids.iter().map(|(path, &id)| (&**path, id)))
    }

    /// The program is so far with [`Action::Delete`].
    pub fn deleted_so_far(&mut self, at: usize) {
        if let Some(d) = &mut self.deleting {
            d.at = at.min(d.of);
        }
    }

    /// Reading or deleting is going on: nothing else can be begun with the tree.
    pub fn is_busy(&self) -> bool {
        self.job.is_some() || self.changes_files() || !self.changes.is_empty()
    }

    /// Something is being deleted or brought back. It belongs to this tree, which stays until then.
    fn changes_files(&self) -> bool {
        self.deleting.is_some() || self.is_restoring()
    }

    /// Something is being brought back from the recycle bin.
    pub fn is_restoring(&self) -> bool {
        self.back.is_some() || self.changes.iter().any(|c| matches!(c, Change::Restored(..)))
    }

    /// Something is going on whose progress is shown.
    pub fn is_waiting(&self) -> bool {
        self.is_busy() || self.dups.is_some() || self.asking.is_some()
    }

    /// Drives may still answer. Those on the network take up to ten seconds, and nobody waits for them.
    pub fn is_listing(&self) -> bool {
        self.drives_rx.is_some()
    }

    // ---- reading

    /// Asks which drives there are and how full they are.
    pub fn load_drives(&mut self) {
        if self.invented.is_none() {
            self.drives_rx = Some(scan::drives(&self.drives, self.waker()));
        }
    }

    /// Reads a drive or folder. What was there before stays until this is done, only a question that is open is gone. Not
    /// while something is being deleted.
    pub fn read(&mut self, path: &Path) {
        self.begin(path, What::Whole, None);
    }

    /// The same with administrator rights, by way of `elevated`: the person has asked for it, so the system may ask back.
    /// After a no everything is as before, without any news.
    pub fn read_elevated(&mut self, path: &Path) {
        self.begin(path, What::Whole, self.elevated.clone().map(|read| (read, true)));
    }

    /// What was read with administrator rights is read again with them, as long as that takes no question.
    fn as_before(&self) -> Option<(Elevated, bool)> {
        self.elevated.clone().filter(|_| self.full && !self.admin).map(|read| (read, false))
    }

    fn begin(&mut self, path: &Path, what: What, elevated: Option<(Elevated, bool)>) {
        if self.changes_files() {
            return;
        }
        self.stop();
        self.withdraw();
        if let Some(found) = self.invented.clone() {
            let took = self.took;
            return self.found(found, took);
        }
        // what was read first may be a link by now, and what must stay is only recognized without links
        let path = path.to_str().map_or_else(|| path.into(), scan::plain);
        self.job = Some((scan::begin(path, what, elevated, self.waker()), None));
    }

    /// A question about entries of the tree means nothing once these are read again or brought back, and are others, or
    /// once there is another question: with a yes to each, all copies of a file could go.
    fn withdraw(&mut self) {
        (self.question, self.asking) = (None, None);
    }

    /// Reads this folder of the tree again, or everything when it is the root. Several one after the other are queued.
    /// A question that is open is gone then.
    /// Also for a program that has changed something there by itself: a folder that is gone leaves the tree.
    pub fn read_again(&mut self, id: u32) {
        let all = matches!(self.job, Some((_, None)));
        let Some(tree) = self.tree.clone().filter(|_| !all && !self.changes_files()) else { return };
        if id == tree.root {
            self.begin(&tree.path, What::Whole, self.as_before());
        } else if self.invented.is_none() && !tree.node(id).is(JUNCTION) {
            self.withdraw();
            self.again.push(id);
            self.quiet = false;
            self.next();
        }
    }

    /// Finds this folder or file, which `News::Found` brings. When it is not in the tree, only the folder it must be in is
    /// read again. What lies somewhere else is read instead of the tree.
    pub fn go_to(&mut self, path: &Path) {
        if self.changes_files() {
            return;
        }
        self.wanted = Some(path.into());
        if self.reading().is_some_and(|(job, all)| all && path.starts_with(&job.path)) || self.has_wanted() {
            return;
        }
        let way: Vec<PathBuf> = path.ancestors().skip(1).map(PathBuf::from).collect();
        let tree = self.tree.as_ref().filter(|_| self.invented.is_none());
        let nearest = tree.and_then(|t| {
            // what a link leads to is not in the tree
            t.find(&way).into_iter().flatten().next().filter(|&id| t.node(id).is_dir() && !t.node(id).is(JUNCTION))
        });
        match nearest {
            Some(id) => self.read_again(id),
            None => self.begin(path, What::Around, None),
        }
        // reading forgets what was wanted before
        self.wanted = Some(path.into());
        if self.job.is_none() {
            self.end_wanted();
        }
    }

    /// True when it is in the tree. Then it is told.
    fn has_wanted(&mut self) -> bool {
        let find = |path: &PathBuf| self.tree.as_ref()?.find(std::slice::from_ref(path))[0];
        let Some(id) = self.wanted.as_ref().and_then(find) else { return false };
        self.wanted = None;
        self.news.push(News::Found(id));
        true
    }

    /// Everything that could have it was read again.
    fn end_wanted(&mut self) {
        if self.has_wanted() || self.job.is_some() {
            return;
        }
        if let Some(path) = self.wanted.take() {
            let title = format!("{} {}", path.display(), t("lässt sich nicht zeigen", "cannot be shown"));
            self.news.push(News::Failed(title, crate::text::reason(&ErrorKind::NotFound.into())));
        }
    }

    fn next(&mut self) {
        let Some(tree) = self.tree.as_ref().filter(|_| self.job.is_none()) else { return };
        while let Some(id) = self.again.pop() {
            if !tree.node(id).is(GONE) {
                let job = scan::begin(tree.path_of(id), What::Again, self.as_before(), self.waker());
                self.job = Some((job, Some(id)));
                return;
            }
        }
    }

    /// Ends the reading that is going on. The tree stays as it was.
    pub fn stop(&mut self) {
        self.again.clear();
        self.wanted = None;
        if let Some((job, _)) = self.job.take() {
            job.p.stop.store(true, Relaxed);
        }
    }

    /// Back to the drives. Not while something is being deleted.
    pub fn close(&mut self) {
        if self.changes_files() {
            return;
        }
        self.stop();
        self.forget();
        self.load_drives();
    }

    fn forget(&mut self) {
        self.stop_dups();
        (self.tree, self.question, self.asking) = (None, None, None);
        self.full = false;
        self.known = dups::Known { order: self.known.order, ..Default::default() };
        self.binned.iter_mut().for_each(|b| b.taken = None);
        self.changes.clear();
        self.marked.clear();
        self.above.clear();
    }

    fn found(&mut self, found: Found, took: Duration) {
        self.forget();
        (self.took, self.by_table, self.full, self.note) = (took, found.by_table, found.admin, found.note);
        (self.searched, self.denied) = (found.tree.root, found.tree.denied());
        self.tree = Some(Arc::new(found.tree));
        self.find_marks();
        self.load_drives();
        self.news.push(News::Read);
        self.end_wanted();
    }

    // ---- duplicates

    /// Looks for files with the same content, of `least` bytes and more. What was found before stays until this is done.
    pub fn find_dups(&mut self, least: u64) {
        self.find_dups_in(self.tree.as_ref().map_or(0, |t| t.root), least);
    }

    /// As `find_dups`, but compares only the files in this folder and below it.
    pub fn find_dups_in(&mut self, folder: u32, least: u64) {
        self.stop_dups();
        if let Some(tree) = &self.tree {
            self.dups = Some((dups::start_in(tree.clone(), folder, least, self.waker()), folder));
        }
    }

    /// Shows these groups, for invented data.
    pub fn invent_dups(&mut self, groups: Vec<dups::Group>) {
        self.stop_dups();
        self.found_dups(groups);
    }

    fn found_dups(&mut self, groups: Vec<dups::Group>) {
        // something may have been deleted while the search ran
        if let Some(tree) = &self.tree {
            self.known.found(tree, groups);
        }
        if let Some(deleting) = &mut self.deleting {
            deleting.old = true;
        }
        self.news.push(News::Dups);
    }

    /// Puts the duplicates in this order, now and whenever others are found: the files of each group, and the groups by their
    /// first file, or by what deleting all but one would bring where the order is by what they take up.
    pub fn sort_dups(&mut self, order: Order) {
        self.known.order = order;
        if let Some(tree) = &self.tree {
            self.known.sort(tree);
        }
        self.news.push(News::Dups);
    }

    /// The order the duplicates are in.
    pub fn dup_order(&self) -> Order {
        self.known.order
    }

    pub fn stop_dups(&mut self) {
        if let Some((d, _)) = self.dups.take() {
            d.p.stop.store(true, Relaxed);
        }
    }

    // ---- signs

    /// Puts these signs at their entries, now and in every tree to come. Those before go.
    pub fn set_marks(&mut self, marks: Vec<Mark>) {
        self.marks = marks;
        self.find_marks();
    }

    fn find_marks(&mut self) {
        self.marked.clear();
        self.above.clear();
        let Some(tree) = self.tree.as_ref().filter(|_| !self.marks.is_empty()) else { return };
        let paths: Vec<PathBuf> = self.marks.iter().map(|m| m.path.clone()).collect();
        self.marked = tree.find(&paths).into_iter().enumerate().filter_map(|(i, id)| Some((id?, i))).collect();
        for (&id, &i) in &self.marked {
            // what lies in a folder with a sign is part of what that says
            if tree.up(id).skip(1).any(|a| self.marked.contains_key(&a)) {
                continue;
            }
            for a in tree.up(id).skip(1) {
                let (sum, first) = self.above.entry(a).or_insert((0, i));
                (*sum, *first) = (sum.saturating_add(self.marks[i].bytes), i.min(*first));
            }
        }
    }

    pub fn mark(&self, id: u32) -> Option<&Mark> {
        self.marked.get(&id).map(|&i| &self.marks[i])
    }

    /// The signs somewhere below a folder that has none of its own: what they say, and their bytes together. For a view
    /// that shows the folder without what is in it.
    pub fn marks_below(&self, id: u32) -> Option<(&str, u64)> {
        self.above.get(&id).filter(|_| !self.marked.contains_key(&id)).map(|&(sum, i)| (&*self.marks[i].text, sum))
    }

    // ---- deleting

    /// These entries without those that lie in another one of them, and without what is gone.
    pub fn outermost(tree: &Tree, ids: impl IntoIterator<Item = u32>) -> Vec<u32> {
        let ids: Vec<u32> = ids.into_iter().filter(|&i| !tree.node(i).is(GONE)).collect();
        let dirs: std::collections::HashSet<u32> = ids.iter().copied().filter(|&i| tree.node(i).is_dir()).collect();
        let inside = |i: u32| !dirs.is_empty() && tree.up(i).skip(1).any(|a| dirs.contains(&a));
        ids.into_iter().filter(|&i| !inside(i)).collect()
    }

    /// Prepares the question whether these may go. `News::Asked` tells when it is there. One that is open is gone then.
    pub fn ask(&mut self, ids: Vec<u32>, way: Way) {
        let Some(tree) = self.tree.clone().filter(|_| !self.is_busy() && !ids.is_empty()) else { return };
        self.withdraw();
        let (stays, known) = (self.stays.clone(), self.known.clone());
        // the tree is let go before anyone hears of the question: they want to change it
        self.asking = Some(background::run(move || question(&tree, ids, way, &stays, &known), self.waker()));
    }

    pub fn question(&self) -> Option<&Question> {
        self.question.as_ref()
    }

    /// The person has answered. With a yes it is `Action::Delete` for the program. When a search has found meanwhile that more
    /// would be lost than the question says, the yes does not count: the question stays, and now says so.
    ///
    /// Of duplicates that go, a copy that stays is looked at once more. When there is none any more with the size and time
    /// it was read with, they are left out, which the report of `News::Deleted` says. As drives may take long to answer,
    /// that happens on a thread of its own: then there is nothing here yet, `deleting` says that it goes on, and
    /// [`Session::go_ahead`] gives the `Action::Delete`.
    pub fn answer(&mut self, yes: bool) -> Option<Action> {
        let mut q = self.question.take().filter(|q| yes && !q.ids.is_empty())?;
        let tree = self.tree.as_ref()?;
        let (lost, parted) = self.known.touched(tree, &q.ids);
        if lost > q.lost {
            q.lost = lost;
            self.question = Some(q);
            return None;
        }
        // a folder may have been read again meanwhile
        let there: Vec<u32> = q.ids.iter().copied().filter(|&i| !tree.node(i).is(GONE)).collect();
        let mut deleting = Deleting {
            of: there.len(),
            question: q,
            ids: HashMap::new(),
            at: 0,
            held: Vec::new(),
            check: None,
            ready: None,
            old: false,
            looks: 1,
        };
        if parted.is_empty() || self.invented.is_some() {
            let paths = there.iter().map(|&i| tree.path_of(i)).collect();
            self.deleting = Some(deleting);
            return self.hand_out(Checked { paths, ids: there, held: Vec::new(), at: Instant::now() });
        }
        let (tree, stop) = (tree.clone(), Arc::new(AtomicBool::new(false)));
        let look = Look { is_there: Arc::new(Copy::is_as_before), limit: LOOK, stop: stop.clone() };
        let rx = background::run(move || last_copies(tree, there, &parted, &look), self.waker());
        deleting.check = Some(Check { rx, stop });
        self.deleting = Some(deleting);
        None
    }

    /// `Action::Delete` for the program, once a yes that had to wait is through. To be asked after each [`Session::news`],
    /// and only by whoever deletes at once: what was seen of the copies counts for one second from the last answer on,
    /// however long it took until then. After that they are looked at again, and there is nothing here until the next
    /// `wake`. When nobody ever asks in time, nothing is deleted, which `News::Deleted` says.
    pub fn go_ahead(&mut self) -> Option<Action> {
        let mut deleting = self.deleting.take_if(|d| d.ready.is_some())?;
        let checked = deleting.ready.take()?;
        if !deleting.old && checked.at.elapsed() < FRESH {
            self.deleting = Some(deleting);
            return self.hand_out(checked);
        }
        // whatever comes of it is news
        (self.wake)();
        if deleting.looks == LOOKS {
            let why = t(
                "Seit der Prüfung der Kopien verging zu viel Zeit. Bitte noch einmal löschen.",
                "Too much time went by since the copies were checked. Please delete again.",
            );
            let late = checked.paths.into_iter().map(|path| (why.to_string(), path));
            self.nothing_goes(checked.held.into_iter().chain(late).collect());
            return None;
        }
        // from the start, as if the person said yes just now
        self.question = Some(deleting.question);
        let action = self.answer(true);
        if let Some(again) = &mut self.deleting {
            again.looks = deleting.looks + 1;
        }
        if self.question.is_some() {
            self.news.push(News::Asked);
        }
        action
    }

    /// The person does not want to delete any more. `Action::StopDelete` for the program, if it was told to delete already;
    /// otherwise that was all, and `News::Deleted` says that nothing was deleted.
    pub fn stop_delete(&mut self) -> Option<Action> {
        self.deleting.as_ref()?;
        if !self.is_checking() {
            return Some(Action::StopDelete);
        }
        self.deleting = None;
        self.news.push(News::Deleted(Report { done: nothing_deleted(), problems: Vec::new() }));
        (self.wake)();
        None
    }

    /// From here on it is up to the program.
    fn hand_out(&mut self, c: Checked) -> Option<Action> {
        if c.paths.is_empty() {
            self.nothing_goes(c.held);
            return None;
        }
        let deleting = self.deleting.as_mut()?;
        (deleting.of, deleting.held) = (c.paths.len(), c.held);
        deleting.ids = c.paths.iter().cloned().zip(c.ids).collect();
        Some(Action::Delete { paths: c.paths, way: deleting.question.way })
    }

    fn nothing_goes(&mut self, problems: Vec<(String, PathBuf)>) {
        self.deleting = None;
        if !problems.is_empty() {
            self.news.push(News::Deleted(Report { done: String::new(), problems }));
        }
    }

    fn has_checked(&mut self) {
        let Some(deleting) = &mut self.deleting else { return };
        match answer_of(&mut deleting.check, |check| &check.rx) {
            None => {}
            Some((Some(checked), _)) if checked.paths.is_empty() => self.nothing_goes(checked.held),
            Some((Some(checked), _)) => deleting.ready = Some(checked),
            // without having looked nothing goes
            Some((None, _)) => {
                self.deleting = None;
                self.failed(t("Das Löschen lässt sich nicht vorbereiten", "Deleting cannot be prepared"));
            }
        }
    }

    /// What became of [`Action::Delete`]. Paths that are not among these count as not touched.
    pub fn deleted(&mut self, outcomes: Vec<Outcome>) {
        if let Some(deleting) = &mut self.deleting {
            (deleting.check, deleting.ready) = (None, None);
            self.changes.push(Change::Deleted(outcomes));
            (self.wake)();
        }
    }

    fn apply_deleted(&mut self, outcomes: Vec<Outcome>) {
        let (Some(mut deleting), Some(tree)) = (self.deleting.take(), self.tree.as_mut()) else { return };
        let tree = Arc::make_mut(tree);
        let held = std::mem::take(&mut deleting.held);
        let (mut gone, mut report) = (Vec::new(), Report { done: String::new(), problems: held });
        for o in outcomes {
            let Some(&id) = deleting.ids.get(&o.path) else { continue };
            match o.left {
                Left::Nothing => gone.push(id),
                Left::Some if tree.node(id).is_dir() => self.again.push(id),
                _ => {}
            }
            if o.left != Left::Nothing || o.why.is_some() {
                report.problems.push((o.why.unwrap_or_default(), o.path));
            }
        }
        let way = deleting.question.way;
        if way == Way::Bin && self.restore.is_some() && !gone.is_empty() {
            let entries = gone.iter().map(|&id| (id, tree.path_of(id))).collect();
            self.binned.push(Binned { entries, taken: Some((tree.taken(&gone), self.known.were(tree, &gone))) });
        }
        let whole = tree.node(tree.root).alloc;
        let all = gone.contains(&tree.root);
        // not what the entries took up: a file that has another name somewhere else still takes it up
        let left = if all {
            0
        } else {
            tree.remove(&gone);
            tree.node(tree.root).alloc
        };
        if !gone.is_empty() {
            report.done = freed_note(gone.len() as u64, whole.saturating_sub(left), way);
        } else if report.problems.is_empty() {
            report.done = nothing_deleted();
        }
        if all {
            // nothing is left to show
            self.again.clear();
            self.close();
        } else {
            self.changed();
        }
        self.news.push(News::Deleted(report));
        self.quiet = true;
        self.next();
    }

    /// The tree is a different one now: everything made from it is made again.
    fn changed(&mut self) {
        let Some(tree) = &self.tree else { return };
        self.known.went(tree);
        self.denied = tree.denied();
        self.find_marks();
        self.load_drives();
        self.news.push(News::Changed);
    }

    // ---- bringing back

    pub fn can_undo(&self) -> bool {
        self.restore.is_some() && self.tree.is_some() && !self.is_busy() && !self.binned.is_empty()
    }

    /// Brings back what went to the recycle bin last. `News::Restored` tells what became of it.
    pub fn undo(&mut self) {
        let Some(restore) = self.restore.clone().filter(|_| self.can_undo()) else { return };
        let Some(last) = self.binned.pop() else { return };
        self.withdraw();
        let paths: Vec<PathBuf> = last.entries.iter().map(|e| e.1.clone()).collect();
        self.back = Some((background::run(move || restore(&paths), self.waker()), last));
    }

    fn apply_restored(&mut self, last: Binned, done: Restored) {
        let Some(tree) = self.tree.as_mut() else { return };
        let (mut back, mut report) = (Vec::new(), Report::default());
        // an answer that is missing is no success
        for ((id, path), r) in
            last.entries.into_iter().zip(done.into_iter().chain(std::iter::repeat(Err(String::new()))))
        {
            match r {
                Ok(()) => back.push((id, path)),
                Err(why) => report.problems.push((why, path)),
            }
        }
        report.done = match &back[..] {
            [] => String::new(),
            [(_, path)] => {
                let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
                format!("{name} {}", t("ist wieder da.", "is back."))
            }
            _ => format!("{} {}", count(back.len() as u64), t("Einträge sind wieder da.", "entries are back.")),
        };
        let Some((taken, groups)) = last.taken else {
            let inside = back.iter().any(|b| b.1.starts_with(&tree.path));
            self.news.push(News::Restored(Vec::new(), report));
            if inside {
                self.read_again(self.tree.as_ref().map_or(0, |t| t.root));
            }
            return;
        };
        let ids: HashSet<u32> = back.iter().map(|b| b.0).collect();
        let tree = Arc::make_mut(tree);
        let again = tree.bring_back(&taken, &ids);
        // ponytail: files in folders that were read again meanwhile are not in their groups until the next search
        self.known.came_back(tree, &groups);
        let ids = back.into_iter().map(|b| b.0).filter(|&i| !tree.node(i).is(GONE)).collect();
        let root = tree.root;
        self.changed();
        self.news.push(News::Restored(ids, report));
        if again.contains(&root) {
            return self.read_again(root);
        }
        again.into_iter().for_each(|id| self.read_again(id));
    }

    // ---- what other threads bring

    /// Takes in what has happened since the last time. To be called before each picture and after each `wake`.
    pub fn news(&mut self) -> Vec<News> {
        match self.drives_rx.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(drives)) => {
                self.drives = drives;
                self.news.push(News::Drives);
                // there may be more waiting
                (self.wake)();
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => self.drives_rx = None,
            _ => {}
        }
        if let Some((read, (job, into))) = answer_of(&mut self.job, |job| &job.0.rx) {
            let read = read.unwrap_or_else(|| (Err(broke_off().into()), job.since.elapsed()));
            self.has_read(job, into, read);
        }
        match answer_of(&mut self.asking, |rx| rx) {
            None => {}
            Some((Some(q), _)) => {
                self.question = Some(q);
                self.news.push(News::Asked);
            }
            // nothing is deleted without having asked what must stay
            Some((None, _)) => {
                self.failed(t("Das Löschen lässt sich nicht vorbereiten", "Deleting cannot be prepared"))
            }
        }
        self.has_checked();
        match answer_of(&mut self.dups, |dups| &dups.0.rx) {
            None => {}
            Some((Some(groups), (_, folder))) => {
                self.searched = folder;
                self.found_dups(groups);
            }
            Some((None, _)) => {
                self.failed(t("Die Suche nach Duplikaten ist gescheitert", "The search for duplicates failed"));
            }
        }
        if let Some((done, (_, last))) = answer_of(&mut self.back, |back| &back.0) {
            self.changes.push(Change::Restored(last, done.unwrap_or_default()));
        }
        self.apply();
        std::mem::take(&mut self.news)
    }

    /// Something in the background broke off.
    fn failed(&mut self, what: &str) {
        self.news.push(News::Failed(what.into(), broke_off().into()));
    }

    fn has_read(&mut self, job: scan::Job, into: Option<u32>, (read, took): scan::Read) {
        match (read, into) {
            // the person said no to the system, and knows that
            (Err(_), _) if job.refused.load(Relaxed) => self.wanted = None,
            (Ok(found), None) => return self.found(found, took),
            (Ok(found), Some(id)) => self.changes.push(Change::Replace(id, found)),
            (Err(_), Some(id)) if job.missing.load(Relaxed) => {
                self.changes.push(Change::Remove(id));
            }
            (Err(_), Some(_)) if self.quiet => {}
            (Err(e), _) => {
                self.wanted = None;
                let title = format!("{} {}", job.path.display(), cannot_be_read());
                self.news.push(News::Failed(title, e));
            }
        }
        self.next();
    }

    /// A search or a picture that is being made on another thread looks at the tree for a moment longer. Changing it now
    /// would have to copy it, which are hundreds of megabytes for a large drive.
    fn apply(&mut self) {
        if self.changes.is_empty() {
            return;
        }
        let since = *self.since.get_or_insert_with(Instant::now);
        let free = self.tree.as_mut().is_none_or(|tree| Arc::get_mut(tree).is_some());
        if !free && since.elapsed() < PATIENCE {
            return;
        }
        self.since = None;
        let read = self.changes.iter().any(|c| matches!(c, Change::Replace(..) | Change::Remove(_)));
        for change in std::mem::take(&mut self.changes) {
            match change {
                Change::Deleted(outcomes) => self.apply_deleted(outcomes),
                Change::Restored(last, done) => self.apply_restored(last, done),
                Change::Replace(id, new) => {
                    let Some(tree) = self.tree.as_mut().filter(|t| !t.node(id).is(GONE)) else { continue };
                    let tree = Arc::make_mut(tree);
                    let less = !new.admin && new.tree.denied() > 0;
                    if tree.replace(id, new.tree) {
                        // what was known of it before is missing now
                        self.full &= !less;
                        self.known.read_again(tree);
                        self.changed();
                    } else {
                        let title = format!("{} {}", tree.path_of(id).display(), cannot_be_read());
                        let why = t(
                            "Kein Platz mehr für weitere Namen. Bitte alles neu einlesen.",
                            "No room for more names. Please read everything again.",
                        );
                        self.news.push(News::Failed(title, why.into()));
                    }
                }
                Change::Remove(id) => {
                    let Some(tree) = self.tree.as_mut() else { continue };
                    Arc::make_mut(tree).remove(&[id]);
                    self.changed();
                }
            }
        }
        if read {
            self.end_wanted();
        }
    }
}

/// Nobody would hear of what the threads find any more.
impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
        self.stop_dups();
    }
}

/// When what runs in the background has ended: its answer, or `None` when it broke off without one. Either way nobody
/// waits for it any more, and what stood in `waits` comes along.
fn answer_of<W, T>(waits: &mut Option<W>, rx: impl Fn(&W) -> &mpsc::Receiver<T>) -> Option<(Option<T>, W)> {
    let answer = match rx(waits.as_ref()?).try_recv() {
        Ok(answer) => Some(answer),
        Err(mpsc::TryRecvError::Disconnected) => None,
        Err(mpsc::TryRecvError::Empty) => return None,
    };
    waits.take().map(|was| (answer, was))
}

fn broke_off() -> &'static str {
    t("Ein Fehler im Programm. Bitte noch einmal versuchen.", "An error in the program. Please try again.")
}

fn cannot_be_read() -> &'static str {
    t("lässt sich nicht lesen", "cannot be read")
}

fn question(tree: &Tree, ids: Vec<u32>, way: Way, stays: &Stays, known: &dups::Known) -> Question {
    let ids = Session::outermost(tree, ids);
    let mut why = stays(tree, &ids).into_iter();
    let mut q = Question { way, ids: Vec::new(), stays: Vec::new(), files: 0, bytes: 0, kept: 0, cloud: 0, lost: 0 };
    for id in ids {
        // an answer that is missing is no permission
        match why.next() {
            Some(None) => q.ids.push(id),
            Some(Some(why)) => q.stays.push((id, why)),
            None => q.stays.push((id, String::new())),
        }
    }
    q.ids.sort_by_key(|&i| (std::cmp::Reverse(tree.node(i).alloc), i));
    for &i in &q.ids {
        let n = tree.node(i);
        q.bytes = q.bytes.saturating_add(n.alloc);
        q.files += n.files as u64 + !n.is_dir() as u64;
    }
    let going: std::collections::HashSet<u32> = q.ids.iter().copied().collect();
    let goes = |&i: &u32| tree.up(i).any(|a| going.contains(&a));
    for i in q.ids.iter().flat_map(|&id| tree.below(id)) {
        let n = tree.node(i);
        // a folder that is only in the cloud was not entered: what is in it nobody knows
        q.cloud += (n.is(CLOUD) && tree.kids(i).is_empty()) as u64;
        if n.alloc > 0 && !n.is_dir() && tree.other_names(i).any(|other| !goes(&other)) {
            q.kept = q.kept.saturating_add(n.alloc);
        }
    }
    q.lost = known.touched(tree, &q.ids).0;
    q
}

/// How the copies that stay are looked at.
struct Look {
    is_there: Arc<dyn Fn(&Copy) -> bool + Send + Sync>,
    /// So long nobody may answer.
    limit: Duration,
    /// Nobody wants to know any more.
    stop: Arc<AtomicBool>,
}

/// The copies of one group that stay.
#[derive(Clone, Copy, PartialEq)]
enum Seen {
    /// One is there as it was.
    There,
    /// None is.
    Gone,
    /// Nobody could say it of all of them.
    Unknown,
}

impl Look {
    /// What of these groups is there. Of what is not answered nobody knows, but all other answers count. While somebody
    /// waited in vain for one, they grew old: then those are asked again without it.
    fn at(&self, groups: &Arc<Vec<Vec<Copy>>>) -> Vec<Seen> {
        let mut seen = vec![Seen::Unknown; groups.len()];
        let mut asked: Vec<usize> = (0..groups.len()).collect();
        while !self.once(groups, &asked, &mut seen) {
            asked.retain(|&at| seen[at] == Seen::There);
        }
        seen
    }

    /// Asks for some of the groups at the same time. False when one of them is not answered.
    fn once(&self, groups: &Arc<Vec<Vec<Copy>>>, asked: &[usize], seen: &mut [Seen]) -> bool {
        let (tx, rx) = mpsc::channel();
        let over = Arc::new(AtomicBool::new(false));
        let (all, is_there, stops) = (groups.clone(), self.is_there.clone(), [self.stop.clone(), over.clone()]);
        let one = move |&at: &usize| {
            let goes_on = |_: &&Copy| !stops.iter().any(|stop| stop.load(Relaxed));
            all[at].iter().take_while(goes_on).any(|copy| {
                let there = is_there(copy);
                tx.send((at, there)).is_err() || there
            });
        };
        // a drive that does not answer holds these threads, but not this one
        let places = asked.to_vec();
        drop(background::run(move || _ = files::map(&places, &one), || {}));
        asked.iter().for_each(|&at| seen[at] = Seen::Unknown);
        let mut open: Vec<usize> = groups.iter().map(Vec::len).collect();
        // it ends as well when all have answered, and when a thread broke off
        while let Ok((at, there)) = rx.recv_timeout(self.limit) {
            open[at] -= 1;
            if there {
                seen[at] = Seen::There;
            } else if open[at] == 0 {
                seen[at] = Seen::Gone;
            }
        }
        // those that still answer need not go on
        over.store(true, Relaxed);
        asked.iter().all(|&at| seen[at] != Seen::Unknown)
    }
}

/// Divides `going`: with some of them would go the last file with its content, as the copy that was to stay is gone or was
/// changed since. `parted` are the groups of which some go and others stay.
fn last_copies(tree: Arc<Tree>, going: Vec<u32>, parted: &[dups::Group], look: &Look) -> Checked {
    let entries: HashSet<u32> = going.iter().copied().collect();
    let copy = |i: u32| {
        let n = tree.node(i);
        Copy { path: tree.path_of(i), size: n.size, mtime: n.mtime }
    };
    // for each group the entries its files go with, and the copies that stay
    let (mut go, mut stay): (Vec<Vec<u32>>, Vec<Vec<Copy>>) = (Vec::new(), Vec::new());
    for g in parted {
        let with: Vec<Option<u32>> = g.ids.iter().map(|&i| tree.up(i).find(|a| entries.contains(a))).collect();
        stay.push(g.ids.iter().zip(&with).filter(|(_, with)| with.is_none()).map(|(&i, _)| copy(i)).collect());
        go.push(with.into_iter().flatten().collect());
    }
    let paths: Vec<PathBuf> = going.iter().map(|&i| tree.path_of(i)).collect();
    // whoever wants to change it need not wait for the drives
    drop(tree);
    let stay = Arc::new(stay);
    let (seen, at) = (look.at(&stay), Instant::now());
    let mut why = HashMap::new();
    for ((go, stay), seen) in go.iter().zip(&*stay).zip(seen) {
        let what = match seen {
            Seen::There => continue,
            Seen::Gone => t(
                "Die Kopie, die bleiben soll, fehlt oder wurde geändert. Bitte neu einlesen:",
                "The copy that was to stay is missing or was changed. Please read again:",
            ),
            // one that nobody can say anything about is none
            Seen::Unknown => t(
                "Die Kopie, die bleiben soll, ließ sich nicht prüfen:",
                "The copy that was to stay could not be checked:",
            ),
        };
        let said = format!("{what} {}", stay.first().map_or(Path::new(""), |copy| &copy.path).display());
        go.iter().for_each(|&i| _ = why.entry(i).or_insert_with(|| said.clone()));
    }
    let mut checked = Checked { paths: Vec::new(), ids: Vec::new(), held: Vec::new(), at };
    for (id, path) in going.into_iter().zip(paths) {
        match why.remove(&id) {
            Some(why) => checked.held.push((why, path)),
            None => {
                checked.paths.push(path);
                checked.ids.push(id);
            }
        }
    }
    checked
}

/// After the person has ended it.
fn nothing_deleted() -> String {
    t("Nichts wurde gelöscht.", "Nothing was deleted.").into()
}

/// "1,2 GB (3) gelöscht."
fn freed_note(n: u64, freed: u64, way: Way) -> String {
    let what = match way {
        Way::ForGood => t("gelöscht", "deleted"),
        Way::Bin => t(
            "im Papierkorb. Der Platz wird frei, sobald er geleert ist",
            "in the recycle bin. The space is free once you empty it",
        ),
    };
    let many = if n == 1 { String::new() } else { format!(" ({})", count(n)) };
    format!("{}{many} {what}.", bytes(freed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree;
    use crate::tree::tests::{TOP, on_top, sample};

    /// Lets everything through that is not called so.
    fn session(stays: &'static str) -> Session {
        let rule = move |tree: &Tree, ids: &[u32]| {
            ids.iter().map(|&i| (tree.name(i) == stays).then(|| "wird gebraucht".to_string())).collect()
        };
        Session::new(Arc::new(rule), || {})
    }

    /// What happens until nothing is going on any more.
    fn settle(s: &mut Session) -> Vec<News> {
        let since = Instant::now();
        let mut all = s.news();
        while s.is_waiting() || s.is_listing() {
            assert!(since.elapsed().as_secs() < 20);
            std::thread::sleep(Duration::from_millis(2));
            all.extend(s.news());
        }
        all
    }

    /// Says yes, and waits until it is clear what may go. Also what else happened until then.
    fn yes(s: &mut Session) -> (Option<Action>, Vec<News>) {
        let (since, mut action, mut all) = (Instant::now(), s.answer(true), Vec::new());
        while action.is_none() && s.deleting().is_some() {
            assert!(since.elapsed().as_secs() < 20);
            std::thread::sleep(Duration::from_millis(1));
            all.extend(s.news());
            in_time(s);
            action = s.go_ahead();
        }
        all.extend(s.news());
        (action, all)
    }

    /// The program asks right after the copies were looked at, however busy the computer is.
    fn in_time(s: &mut Session) {
        if let Some(ready) = s.deleting.as_mut().and_then(|d| d.ready.as_mut()) {
            ready.at = Instant::now() + LOOK;
        }
    }

    fn write(path: PathBuf, bytes: usize) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![7; bytes]).unwrap();
    }

    #[test]
    fn read_ask_delete_and_go_on_without_reading_everything_again() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        for (name, bytes) in [("weg/a.bin", 90_000), ("weg/tief/b.bin", 50_000), ("halb/x", 9_000), ("bleibt", 70_000)]
        {
            write(dir.join(name), bytes);
        }
        let mut s = session("bleibt");
        s.set_marks(vec![Mark { path: dir.join("weg"), text: "Kann weg".into(), bytes: 1, id: 7 }]);
        s.read(&dir);
        assert!(s.is_busy() && matches!(settle(&mut s)[..], [News::Read, News::Drives, ..]));
        let tree = s.tree().unwrap().clone();
        let id = |name: &str| tree.find(&[dir.join(name)])[0].unwrap();
        assert_eq!((s.mark(id("weg")).map(|m| m.id), s.mark(id("halb"))), (Some(7), None));

        let all = ["weg", "weg/tief", "weg/tief/b.bin", "halb", "bleibt"].map(id);
        let outer = Session::outermost(&tree, all);
        assert_eq!(outer, [id("weg"), id("halb"), id("bleibt")]);
        s.ask(outer, Way::ForGood);
        assert!(matches!(settle(&mut s)[..], [News::Asked]));
        let q = s.question().unwrap();
        assert_eq!((&q.ids[..], q.files, q.lost), (&[id("weg"), id("halb")][..], 3, 0));
        assert_eq!(q.stays, [(id("bleibt"), "wird gebraucht".into())]);
        assert_eq!(s.answer(false), None);
        assert!(s.question().is_none() && !s.is_busy());

        s.ask(vec![id("weg"), id("halb")], Way::ForGood);
        settle(&mut s);
        let Some(Action::Delete { paths, way: Way::ForGood }) = s.answer(true) else { panic!() };
        assert_eq!((&paths[..], s.deleting()), (&[dir.join("weg"), dir.join("halb")][..], Some((Way::ForGood, 0, 2))));
        // nothing else can begin meanwhile
        s.read(&dir);
        s.close();
        s.read_again(id("weg"));
        assert!(s.reading().is_none() && s.tree().is_some());

        std::fs::remove_dir_all(dir.join("weg")).unwrap();
        std::fs::remove_file(dir.join("halb/x")).unwrap();
        write(dir.join("halb/neu"), 20_000);
        s.deleted(vec![
            Outcome { path: dir.join("weg"), left: Left::Nothing, why: None },
            Outcome { path: dir.join("halb"), left: Left::Some, why: Some("benutzt".into()) },
            Outcome { path: "nie gefragt".into(), left: Left::Nothing, why: None },
        ]);
        // someone still looks at the tree: it is waited for and not copied
        assert!(s.news().is_empty() && s.is_busy());
        let weg = tree.node(id("weg")).alloc;
        let (halb, bleibt) = (id("halb"), id("bleibt"));
        drop(tree);
        let news = settle(&mut s);
        let report = news.iter().find_map(|n| if let News::Deleted(r) = n { Some(r) } else { None }).unwrap();
        assert_eq!(report.done, format!("{} gelöscht.", bytes(weg)));
        assert_eq!(report.problems, [("benutzt".to_string(), dir.join("halb"))]);
        let tree = s.tree().unwrap();
        assert_eq!((tree.kids(tree.root), tree.node(tree.root).files), (&[bleibt, halb][..], 2));
        assert_eq!(tree.name(tree.kids(halb)[0]), "neu");
        assert!(s.marked.is_empty(), "its folder is gone");

        // the folder that was read itself
        s.ask(vec![0], Way::Bin);
        settle(&mut s);
        s.answer(true).unwrap();
        s.deleted(vec![Outcome { path: dir.clone(), left: Left::Nothing, why: None }]);
        let news = settle(&mut s);
        assert!(s.tree().is_none() && !s.drives.is_empty());
        assert!(news.iter().any(|n| matches!(n, News::Deleted(r) if r.done.contains("Papierkorb"))));
        s.read(&dir.join("fehlt"));
        assert!(matches!(&settle(&mut s)[..], [News::Failed(_, why), ..] if why == "Das gibt es nicht (mehr)."));
    }

    /// Reads as somebody with administrator rights who finds one file more, says no to `no`, and notes what was asked.
    fn helper(no: &Arc<AtomicBool>) -> (Elevated, mpsc::Receiver<(PathBuf, bool)>) {
        let (tx, asked) = mpsc::channel();
        let (tx, no) = (std::sync::Mutex::new(tx), no.clone());
        let read = move |path: &Path, _: &scan::Progress, ask: bool| {
            tx.lock().unwrap().send((path.to_path_buf(), ask)).unwrap();
            if no.load(Relaxed) {
                return None;
            }
            let mut b = tree::Builder::new(path);
            b.add(0, "geheim", tree::Kind::File(500), 0);
            let locked = b.add(0, "zu", tree::Kind::Folder, 0);
            b.flag(locked, tree::DENIED);
            Some(Ok(Found { tree: b.build(), by_table: false, admin: true, note: None }))
        };
        (Arc::new(read), asked)
    }

    #[test]
    fn administrator_rights_only_after_a_question() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        write(dir.join("eins/x"), 10);
        let no = Arc::new(AtomicBool::new(true));
        let mut s = session("");
        // the runners of GitHub have them
        s.admin = false;
        s.offers.elevate = true;
        let (read, asked) = helper(&no);
        s.elevated = Some(read);
        let files = |s: &Session| s.tree().map(|t| t.node(t.root).files);
        s.read(&dir);
        settle(&mut s);
        assert!(asked.try_recv().is_err() && s.could_elevate() != sys::is_admin(), "nobody is asked without a click");

        // a no changes nothing and says nothing
        let before = s.tree().unwrap().clone();
        s.read_elevated(&dir);
        assert!(s.reading().unwrap().0.asks);
        assert!(settle(&mut s).is_empty() && Arc::ptr_eq(&before, s.tree().unwrap()));
        assert_eq!(asked.try_recv().unwrap(), (dir.clone(), true));
        drop(before);

        no.store(false, Relaxed);
        s.read_elevated(&dir);
        assert!(settle(&mut s).iter().any(|n| matches!(n, News::Read)));
        assert_eq!((files(&s), s.denied(), s.hidden(), s.could_elevate()), (Some(1), 1, 0, false));
        assert_eq!(asked.try_recv().unwrap(), (dir.clone(), true));

        // from now on it is read again like that, but without a question
        s.read_again(0);
        settle(&mut s);
        assert_eq!((asked.try_recv().unwrap(), files(&s)), ((dir.clone(), false), Some(1)));
        let locked = id(&s, &dir, "zu");
        std::fs::create_dir(dir.join("zu")).unwrap();
        s.read_again(locked);
        settle(&mut s);
        assert_eq!((asked.try_recv().unwrap(), files(&s)), ((dir.join("zu"), false), Some(2)));
        assert!(s.full);

        // the helper is gone: as always, and then the rights can be asked for again
        no.store(true, Relaxed);
        s.read_again(0);
        settle(&mut s);
        assert_eq!((asked.try_recv().unwrap(), files(&s)), ((dir.clone(), false), Some(1)));
        assert_eq!((s.full, s.could_elevate()), (sys::is_admin(), !sys::is_admin()));
        assert!(s.tree().unwrap().find(&[dir.join("eins/x")])[0].is_some());
    }

    #[test]
    fn rights_of_this_computer_mean_nothing_on_another_one() {
        let mut s = session("");
        s.admin = false;
        s.offers.elevate = true;
        let drive = |path: &str, local| Drive { path: path.into(), local, ..Default::default() };
        let (near, far) = if cfg!(windows) { ("C:\\", "Z:\\") } else { ("/", "/mnt/server") };
        for (path, may) in [(near, true), (far, false)] {
            s.invent(vec![drive(near, true), drive(far, false)], tree::Builder::new(path).build(), Duration::ZERO);
            s.read(path.as_ref());
            assert_eq!(s.could_elevate(), may, "{path}");
        }
    }

    #[test]
    fn duplicates_shrink_with_the_tree() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        for (name, bytes) in [("a/1", 9_000), ("a/2", 9_000), ("3", 9_000), ("x", 5_000), ("y", 5_000)] {
            write(dir.join(name), bytes);
        }
        let mut s = session("");
        s.read(&dir);
        settle(&mut s);
        s.find_dups(1);
        assert!(s.comparing().is_some() && matches!(settle(&mut s)[..], [News::Dups]));
        assert_eq!(s.groups().unwrap().iter().map(|g| g.ids.len()).collect::<Vec<_>>(), [3, 2]);
        let find = |s: &Session, names: &[&str]| -> Vec<u32> {
            let paths: Vec<PathBuf> = names.iter().map(|n| dir.join(n)).collect();
            s.tree().unwrap().find(&paths).into_iter().flatten().collect()
        };
        for (names, lost) in [(&["a", "3", "x"][..], 1), (&["a"], 0), (&["x", "y", "a", "3"], 2)] {
            let ids = find(&s, names);
            s.ask(ids, Way::ForGood);
            settle(&mut s);
            assert_eq!(s.question().unwrap().lost, lost, "{names:?}");
        }
        let ids = find(&s, &["a"]);
        s.ask(ids, Way::ForGood);
        settle(&mut s);
        yes(&mut s);
        s.deleted(vec![Outcome { path: dir.join("a"), left: Left::Nothing, why: None }]);
        settle(&mut s);
        assert_eq!(s.groups().unwrap().len(), 1);
    }

    /// Three files with the same content: `eins/a`, `zwei/b` and `c`.
    fn copies(dir: &Path) {
        for name in ["eins/a", "zwei/b", "c"] {
            write(dir.join(name), 6);
        }
    }

    fn id(s: &Session, dir: &Path, name: &str) -> u32 {
        s.tree().unwrap().find(&[dir.join(name)])[0].unwrap_or_else(|| panic!("{name}"))
    }

    fn delete(s: &mut Session, dir: &Path, names: &[&str], way: Way, bin: Option<&Path>) {
        s.ask(names.iter().map(|name| id(s, dir, name)).collect(), way);
        while s.question().is_none() {
            std::thread::sleep(Duration::from_millis(1));
            s.news();
        }
        let mut going = yes(s).0;
        // a search may have ended since the question was made
        if going.is_none() {
            going = yes(s).0;
        }
        let Some(Action::Delete { paths, .. }) = going else { panic!() };
        assert!(s.going().count() == paths.len());
        for path in &paths {
            match bin {
                Some(bin) => std::fs::rename(path, bin.join(path.file_name().unwrap())).unwrap(),
                None if path.is_dir() => std::fs::remove_dir_all(path).unwrap(),
                None => std::fs::remove_file(path).unwrap(),
            }
        }
        s.deleted(paths.into_iter().map(|path| Outcome { path, left: Left::Nothing, why: None }).collect());
    }

    /// Whatever happened since files alike were found, as long as this is the same tree: the last ones do not go without
    /// the question saying so.
    #[test]
    fn the_last_copy_is_never_forgotten() {
        type Step = fn(&mut Session, &Path);
        let settled: Step = |s, _| _ = settle(s);
        let search: Step = |s, _| s.find_dups(1);
        // a step that is not the last may end or not before the next one begins
        let steps: [(&str, &[Step]); 14] = [
            ("nothing", &[]),
            ("a search runs", &[search]),
            ("a search is stopped", &[search, |s, _| s.stop_dups()]),
            ("a search ends", &[search, settled]),
            ("a search for larger files ends", &[|s, _| s.find_dups(1 << 20), settled]),
            ("a search in another folder ends", &[|s, dir| s.find_dups_in(id(s, dir, "eins"), 1), settled]),
            ("a folder is read again", &[|s, dir| s.read_again(id(s, dir, "eins")), settled]),
            (
                "one after the other is",
                &[
                    |s, dir| s.read_again(id(s, dir, "eins")),
                    settled,
                    |s, dir| s.read_again(id(s, dir, "zwei")),
                    settled,
                ],
            ),
            ("read again during a search", &[search, |s, dir| s.read_again(id(s, dir, "eins")), settled]),
            (
                "a copy goes during a search",
                &[search, |s, dir| delete(s, dir, &["eins/a"], Way::ForGood, None), settled],
            ),
            (
                "one after the other goes",
                &[
                    |s, dir| delete(s, dir, &["eins/a"], Way::ForGood, None),
                    settled,
                    |s, dir| delete(s, dir, &["c"], Way::ForGood, None),
                    settled,
                ],
            ),
            ("a folder and a file go", &[|s, dir| delete(s, dir, &["eins", "c"], Way::ForGood, None), settled]),
            (
                "deleting is stopped",
                &[
                    |s, dir| {
                        s.ask(vec![id(s, dir, "eins/a"), id(s, dir, "c")], Way::ForGood);
                        settle(s);
                        yes(s).0.unwrap();
                        s.deleted(Vec::new());
                    },
                    settled,
                ],
            ),
            (
                "a folder went only in part",
                &[
                    |s, dir| {
                        s.ask(vec![id(s, dir, "eins")], Way::ForGood);
                        settle(s);
                        yes(s).0.unwrap();
                        s.deleted(vec![Outcome { path: dir.join("eins"), left: Left::Some, why: Some("x".into()) }]);
                    },
                    settled,
                ],
            ),
        ];
        for (what, steps) in steps {
            let dir = tempfile::tempdir().unwrap();
            let dir = scan::tidy(dir.path().to_str().unwrap());
            copies(&dir);
            let mut s = session("");
            s.read(&dir);
            settle(&mut s);
            s.find_dups(1);
            settle(&mut s);
            assert_eq!(s.groups().unwrap()[0].ids.len(), 3);
            for step in steps {
                step(&mut s, &dir);
            }
            let tree = s.tree().unwrap().clone();
            let files: Vec<u32> = tree.below(0).filter(|&i| !tree.node(i).is_dir()).collect();
            let folders: Vec<u32> =
                files.iter().map(|&i| if tree.name(i) == "c" { i } else { tree.node(i).parent }).collect();
            drop(tree);
            assert!(!files.is_empty(), "{what}");
            for ids in [files.clone(), folders.clone(), [files, folders].concat()] {
                s.ask(ids, Way::Bin);
                settle(&mut s);
                let q = s.question().unwrap();
                assert!(q.lost == 1 && q.is_serious(), "{what}: {q:?}");
            }
        }
    }

    /// While the person reads the question, a search finds that these are the last ones.
    #[test]
    fn a_yes_counts_only_for_what_was_asked() {
        let mut s = session("");
        s.invent(Vec::new(), sample(), Duration::ZERO);
        s.read(Path::new(TOP));
        s.ask(vec![2, 3], Way::Bin);
        settle(&mut s);
        assert_eq!(s.question().unwrap().lost, 0);
        s.invent_dups(vec![dups::Group { size: 9, ids: vec![2, 3] }]);
        assert!(s.answer(true).is_none() && s.question().unwrap().lost == 1);
        assert!(matches!(s.answer(true), Some(Action::Delete { .. })));
    }

    /// Into the list of the duplicates, the last deletion first, whatever was read in between.
    #[test]
    fn what_went_to_the_bin_can_be_brought_back() {
        let (dir, bin) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (dir, bin) = (scan::tidy(dir.path().to_str().unwrap()), bin.path().to_path_buf());
        copies(&dir);
        let mut s = session("");
        s.read(&dir);
        settle(&mut s);
        s.find_dups(1);
        settle(&mut s);
        let state = |s: &Session| {
            let n = s.tree().unwrap().node(0);
            (s.groups().map(<[_]>::to_vec), n.files, n.alloc, n.dirs)
        };
        // without a way back nothing is offered
        delete(&mut s, &dir, &["c"], Way::Bin, Some(&bin));
        settle(&mut s);
        assert!(!s.can_undo());
        std::fs::rename(bin.join("c"), dir.join("c")).unwrap();
        s.read(&dir);
        settle(&mut s);
        s.find_dups(1);
        settle(&mut s);
        let from = bin.clone();
        s.restore = Some(Arc::new(move |paths| {
            let one =
                |p: &PathBuf| std::fs::rename(from.join(p.file_name().unwrap()), p).map_err(|_| "leer".to_string());
            paths.iter().map(one).collect()
        }));
        let undo = |s: &mut Session| {
            s.ask(vec![id(s, &dir, "eins")], Way::Bin);
            while s.question().is_none() {
                s.news();
            }
            assert!(s.can_undo());
            s.undo();
            assert!(s.question().is_none() && s.answer(true).is_none(), "one thing after the other");
            assert!(s.is_restoring() && s.is_busy() && !s.can_undo());
            // the tree stays meanwhile
            s.close();
            let news = settle(s);
            news.into_iter().find_map(|n| if let News::Restored(ids, r) = n { Some((ids, r)) } else { None }).unwrap()
        };
        let whole = state(&s);
        // a file, then the folder of another
        delete(&mut s, &dir, &["eins/a"], Way::Bin, Some(&bin));
        settle(&mut s);
        let one = state(&s);
        delete(&mut s, &dir, &["zwei"], Way::Bin, Some(&bin));
        settle(&mut s);
        assert!(s.groups().unwrap().is_empty());
        undo(&mut s);
        assert_eq!(state(&s), one);
        let (ids, report) = undo(&mut s);
        assert_eq!((state(&s), ids), (whole, vec![id(&s, &dir, "eins/a")]));
        assert!(report.done == "a ist wieder da." && report.problems.is_empty() && !s.can_undo());
        // the folder was read again, then everything
        delete(&mut s, &dir, &["eins/a"], Way::Bin, Some(&bin));
        settle(&mut s);
        s.read_again(id(&s, &dir, "eins"));
        settle(&mut s);
        undo(&mut s);
        assert_eq!(state(&s).1, 3);
        delete(&mut s, &dir, &["c"], Way::Bin, Some(&bin));
        settle(&mut s);
        s.read_again(0);
        settle(&mut s);
        assert_eq!(state(&s).1, 2);
        assert!(undo(&mut s).0.is_empty());
        assert_eq!(state(&s).1, 3);
        // for good is for good, and what is not in the recycle bin any more is said
        delete(&mut s, &dir, &["c"], Way::ForGood, None);
        settle(&mut s);
        assert!(!s.can_undo());
        delete(&mut s, &dir, &["eins/a", "zwei/b"], Way::Bin, Some(&bin));
        settle(&mut s);
        std::fs::remove_file(bin.join("a")).unwrap();
        let (ids, report) = undo(&mut s);
        assert_eq!((ids, report.done), (vec![id(&s, &dir, "zwei/b")], "b ist wieder da.".into()));
        assert_eq!(report.problems, [("leer".to_string(), dir.join("eins/a"))]);
    }

    #[test]
    fn a_junction_is_not_read_again() {
        let mut b = tree::Builder::new(TOP);
        let link = b.add(0, "Verweis", tree::Kind::Folder, 0);
        b.flag(link, JUNCTION);
        let mut s = session("");
        s.tree = Some(Arc::new(b.build()));
        s.read_again(link);
        assert!(!s.is_busy());
    }

    /// The program knows of something that came after reading. Only the folder it is in is read again.
    #[test]
    fn going_to_what_is_new() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        for name in ["a/tief/x", "b/x"] {
            write(dir.join(name), 9_000);
        }
        let mut s = session("");
        s.go_to(&dir.join("a"));
        let name = |s: &Session, news: &[News]| {
            let tree = s.tree().unwrap();
            news.iter().find_map(|n| if let News::Found(id) = n { Some(tree.path_of(*id)) } else { None })
        };
        let news = settle(&mut s);
        assert_eq!((name(&s, &news), &s.tree().unwrap().path), (Some(dir.join("a")), &dir.join("a")));
        s.read(&dir);
        // while it is being read there is nothing more to read
        s.go_to(&dir.join("b/x"));
        let news = settle(&mut s);
        assert_eq!((name(&s, &news), &s.tree().unwrap().path), (Some(dir.join("b/x")), &dir));

        write(dir.join("a/tief/neu/y"), 9_000);
        write(dir.join("b/auch"), 9_000);
        s.go_to(&dir.join("a/tief/neu/y"));
        assert!(!s.reading().unwrap().1);
        let news = settle(&mut s);
        assert_eq!((name(&s, &news), &s.tree().unwrap().path), (Some(dir.join("a/tief/neu/y")), &dir));
        assert_eq!(s.tree().unwrap().node(0).files, 3, "the rest was not read again");
        // what is not there at all is said, and the tree stays
        s.go_to(&dir.join("a/tief/fehlt"));
        let news = settle(&mut s);
        assert!(news.iter().any(|n| matches!(n, News::Failed(what, _) if what.contains("fehlt"))));
        assert_eq!((name(&s, &news), &s.tree().unwrap().path), (None, &dir));
    }

    /// Two names of one file in different folders: deleting one frees nothing.
    #[test]
    fn a_file_with_another_name_elsewhere_stays_in_use() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        for name in ["a/eins", "b/allein"] {
            write(dir.join(name), 90_000);
        }
        std::fs::hard_link(dir.join("a/eins"), dir.join("b/zwei")).unwrap();
        let mut s = session("");
        s.read(&dir);
        settle(&mut s);
        let ids = s.tree().unwrap().find(&[dir.join("a"), dir.join("b")]);
        let [a, b] = [ids[0].unwrap(), ids[1].unwrap()];
        let one = s.tree().unwrap().node(a).alloc;
        for (ids, kept) in [(vec![b], 0), (vec![a, b], 0), (vec![a], one)] {
            s.ask(ids, Way::ForGood);
            settle(&mut s);
            let q = s.question().unwrap();
            assert_eq!((q.kept, q.warnings().len()), (kept, (kept > 0) as usize));
        }
        s.answer(true);
        s.deleted(vec![Outcome { path: dir.join("a"), left: Left::Nothing, why: None }]);
        let news = settle(&mut s);
        assert!(news.iter().any(|n| matches!(n, News::Deleted(r) if r.done == "0 B gelöscht.")), "{news:?}");
        assert_eq!(s.tree().unwrap().node(0).alloc, 2 * one);
    }

    /// Deleting them here deletes them everywhere, so that is counted wherever they lie.
    #[test]
    fn files_of_a_cloud_are_counted() {
        let mut b = tree::Builder::new(TOP);
        let cloud = b.add(0, "OneDrive", tree::Kind::Folder, 0);
        let far = b.add(cloud, "nur dort", tree::Kind::Folder, 0);
        let film = b.add(cloud, "Hochzeit.mp4", tree::Kind::File(9), 0);
        b.add(cloud, "gewöhnlich", tree::Kind::File(9), 0);
        [cloud, far, film].into_iter().for_each(|id| b.flag(id, CLOUD));
        let mut s = session("");
        s.invent(Vec::new(), b.build(), Duration::ZERO);
        s.read(Path::new(TOP));
        for (ids, cloud) in [(vec![film], 1), (vec![0, film], 2)] {
            s.ask(ids, Way::Bin);
            settle(&mut s);
            let q = s.question().unwrap();
            assert_eq!((q.cloud, q.is_serious(), q.ids.len()), (cloud, true, 1));
        }
    }

    #[test]
    fn folders_know_of_the_signs_below_them() {
        let mark = |path: &str, bytes| Mark { path: on_top(path), text: format!("weg: {path}"), bytes, id: 0 };
        let mut s = session("");
        s.invent(Vec::new(), sample(), Duration::ZERO);
        s.set_marks(vec![mark("a/sub/y.txt", 5), mark("a/sub", 7), mark("b.bin", 20)]);
        s.read(Path::new(TOP));
        // what lies in the marked folder does not count twice
        assert_eq!(
            [0, 1, 4, 2].map(|i| s.marks_below(i)),
            [Some(("weg: a/sub", 27)), Some(("weg: a/sub", 7)), None, None]
        );
    }

    /// The program did something by itself, perhaps in another of its pages.
    #[test]
    fn folders_that_changed_outside() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        for name in ["a/x", "b/x", "c/x"] {
            write(dir.join(name), 9_000);
        }
        let mut s = session("");
        s.read(&dir);
        settle(&mut s);
        std::fs::remove_dir_all(dir.join("a")).unwrap();
        std::fs::remove_file(dir.join("b/x")).unwrap();
        write(dir.join("c/neu"), 9_000);
        let tree = s.tree().unwrap().clone();
        let ids: Vec<u32> = tree.find(&["a", "b", "c"].map(|n| dir.join(n))).into_iter().flatten().collect();
        drop(tree);
        ids.iter().for_each(|&id| s.read_again(id));
        assert!(!settle(&mut s).iter().any(|n| matches!(n, News::Failed(..))));
        let tree = s.tree().unwrap();
        assert_eq!((tree.node(0).files, tree.node(0).dirs, tree.node(ids[0]).is(GONE)), (2, 2, true));
    }

    #[test]
    fn invented_data_never_touches_the_computer() {
        let mut s = session("");
        let drive = Drive { path: TOP.into(), total: 100, free: 40, ..Default::default() };
        s.invent(vec![drive.clone()], sample(), Duration::from_secs(2));
        s.load_drives();
        s.read(&on_top("egal"));
        assert!(!s.is_waiting() && matches!(s.news()[..], [News::Read]));
        assert_eq!((s.drive(), s.hidden(), s.how().0.as_secs()), (Some(&drive), 0, 2));
    }

    /// A program that forgets an entry in its answer gives no permission.
    #[test]
    fn without_an_answer_it_stays() {
        let mut s = Session::new(Arc::new(|_, _| vec![None]), || {});
        s.invent(Vec::new(), sample(), Duration::ZERO);
        s.read(Path::new(TOP));
        s.ask(vec![1, 2], Way::Bin);
        settle(&mut s);
        let q = s.question().unwrap();
        assert_eq!((&q.ids[..], q.stays.len()), (&[1][..], 1));
    }

    /// What runs in the background may break off: the rule of the program is foreign code, and so is what it calls. Then
    /// that is said, and the session does not wait for it any more.
    #[test]
    fn a_thread_that_dies_is_not_waited_for() {
        let woken = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let wake = woken.clone();
        let mut s =
            Session::new(Arc::new(|_: &Tree, _: &[u32]| panic!("on purpose")), move || wake.store(true, Relaxed));
        s.invent(Vec::new(), sample(), Duration::ZERO);
        s.read(Path::new(TOP));
        s.news();
        s.ask(vec![2], Way::Bin);
        // a view sleeps until it is woken
        let since = Instant::now();
        while !woken.load(Relaxed) {
            assert!(since.elapsed().as_secs() < 20, "nobody was woken");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(matches!(s.news()[..], [News::Failed(..)]) && !s.is_waiting() && s.question().is_none());

        s.dups = Some((dups::Job { p: Default::default(), rx: mpsc::channel().1 }, 0));
        assert!(matches!(s.news()[..], [News::Failed(..)]) && !s.is_waiting());

        for into in [None, Some(1)] {
            let mut job = scan::start(on_top("gibt es nicht"), false, || {});
            job.rx = mpsc::channel().1;
            s.job = Some((job, into));
            assert!(matches!(s.news()[..], [News::Failed(..)]) && !s.is_waiting());
        }
        assert!(s.tree().is_some());
    }

    /// Whatever happened to the copy that is to stay: the others only go while it is there as it was compared.
    #[test]
    fn the_copy_that_stays_is_looked_at_before_the_others_go() {
        type Step = fn(&Path);
        let cases: [(&str, &[&str], Step, &[&str]); 7] = [
            ("nothing happened", &["eins/a", "zwei/b"], |_| {}, &[]),
            (
                "it is gone",
                &["eins/a", "zwei/b"],
                |dir| std::fs::remove_file(dir.join("c")).unwrap(),
                &["eins/a", "zwei/b"],
            ),
            (
                "it is longer",
                &["eins/a"],
                |dir| ["zwei/b", "c"].iter().for_each(|f| write(dir.join(f), 7)),
                &["eins/a"],
            ),
            ("another one is as it was", &["eins/a"], |dir| write(dir.join("c"), 7), &[]),
            ("a folder goes", &["eins", "zwei"], |dir| std::fs::remove_file(dir.join("c")).unwrap(), &["eins", "zwei"]),
            (
                "it is a folder now",
                &["eins/a", "zwei/b"],
                |dir| {
                    std::fs::remove_file(dir.join("c")).unwrap();
                    std::fs::create_dir(dir.join("c")).unwrap();
                },
                &["eins/a", "zwei/b"],
            ),
            (
                "as long, but written later",
                &["eins/a", "zwei/b"],
                |dir| {
                    let file = std::fs::File::options().write(true).open(dir.join("c")).unwrap();
                    file.set_modified(std::time::SystemTime::now() + Duration::from_secs(60)).unwrap();
                },
                &["eins/a", "zwei/b"],
            ),
        ];
        for (what, names, step, kept) in cases {
            let dir = tempfile::tempdir().unwrap();
            let dir = scan::tidy(dir.path().to_str().unwrap());
            copies(&dir);
            write(dir.join("allein"), 99);
            let mut s = session("");
            s.read(&dir);
            settle(&mut s);
            s.find_dups(1);
            settle(&mut s);
            let ids: Vec<u32> = names.iter().chain(&["allein"]).map(|name| id(&s, &dir, name)).collect();
            s.ask(ids.clone(), Way::ForGood);
            settle(&mut s);
            assert_eq!(s.question().unwrap().lost, 0, "{what}");
            step(&dir);
            let Some(Action::Delete { mut paths, .. }) = yes(&mut s).0 else { panic!("{what}") };
            assert_eq!(s.deleting().unwrap().2, paths.len(), "{what}");
            paths.sort();
            let goes = names.iter().filter(|n| !kept.contains(n)).chain(&["allein"]);
            let mut goes: Vec<PathBuf> = goes.map(|n| dir.join(n)).collect();
            goes.sort();
            assert_eq!(paths, goes, "{what}");
            s.deleted(Vec::new());
            let news = settle(&mut s);
            let report = news.iter().find_map(|n| if let News::Deleted(r) = n { Some(r) } else { None }).unwrap();
            let mut said: Vec<&PathBuf> = report.problems.iter().map(|p| &p.1).collect();
            said.sort();
            assert_eq!(said, kept.iter().map(|n| dir.join(n)).collect::<Vec<_>>().iter().collect::<Vec<_>>(), "{what}");
            assert!(report.problems.iter().all(|p| p.0.contains("Kopie")), "{what}: {report:?}");
            // when nothing at all may go, that is said too
            if !kept.is_empty() {
                s.ask(ids[..names.len()].to_vec(), Way::ForGood);
                settle(&mut s);
                let (action, news) = yes(&mut s);
                assert!(action.is_none() && !s.is_busy());
                assert!(matches!(&news[..], [News::Deleted(r)] if r.problems.len() == kept.len()), "{what}");
            }
        }
    }

    /// Three copies of which one is to go, and the question about it.
    fn asked_about_a_copy(dir: &Path) -> Session {
        copies(dir);
        let mut s = session("");
        s.read(dir);
        settle(&mut s);
        s.find_dups(1);
        settle(&mut s);
        s.ask(vec![id(&s, dir, "eins/a")], Way::ForGood);
        settle(&mut s);
        s
    }

    /// Waits until the copies were looked at. The program does not ask yet.
    fn until_ready(s: &mut Session) {
        let since = Instant::now();
        while s.deleting.as_ref().is_some_and(|d| d.ready.is_none()) {
            assert!(since.elapsed().as_secs() < 20);
            std::thread::sleep(Duration::from_millis(1));
            assert!(s.news().is_empty());
        }
    }

    /// Nobody asks for so long that what was seen of the copies does not count any more.
    fn nobody_asks(s: &mut Session) {
        until_ready(s);
        let ready = s.deleting.as_mut().unwrap().ready.as_mut().unwrap();
        ready.at = ready.at.checked_sub(FRESH).unwrap();
    }

    /// The window is not shown for a while, and until then the copies that were to stay go elsewhere.
    #[test]
    fn an_old_look_at_the_copies_does_not_count() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        let mut s = asked_about_a_copy(&dir);
        assert_eq!(s.answer(true), None);
        until_ready(&mut s);
        ["zwei/b", "c"].iter().for_each(|name| std::fs::remove_file(dir.join(name)).unwrap());
        // reading is not possible meanwhile, and a second question neither
        s.read_again(0);
        s.ask(vec![id(&s, &dir, "c")], Way::ForGood);
        std::thread::sleep(FRESH);
        assert_eq!(s.go_ahead(), None);
        let news = settle(&mut s);
        assert!(matches!(&news[..], [News::Deleted(r)] if r.problems[0].0.contains("fehlt")), "{news:?}");
        assert!(s.go_ahead().is_none() && dir.join("eins/a").exists());
    }

    #[test]
    fn copies_are_looked_at_again_but_not_for_ever() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        for late in 1..=LOOKS {
            let mut s = asked_about_a_copy(&dir);
            assert_eq!(s.answer(true), None);
            let mut woken = Arc::new(AtomicBool::new(false));
            for _ in 0..late {
                nobody_asks(&mut s);
                // not the one the look before still has
                woken = Arc::new(AtomicBool::new(false));
                let wakes = woken.clone();
                s.wake = Arc::new(move || wakes.store(true, Relaxed));
                assert!(s.go_ahead().is_none() && s.going().next().is_none());
            }
            if late < LOOKS {
                until_ready(&mut s);
                in_time(&mut s);
                assert!(matches!(s.go_ahead(), Some(Action::Delete { paths, .. }) if paths == [dir.join("eins/a")]));
                continue;
            }
            assert!(woken.load(Relaxed), "nobody would hear of it");
            let news = s.news();
            assert!(!s.is_busy() && s.go_ahead().is_none());
            let [News::Deleted(r)] = &news[..] else { panic!("{news:?}") };
            assert!(
                r.done.is_empty() && r.problems[0].0.ends_with("verging zu viel Zeit. Bitte noch einmal löschen."),
                "{r:?}"
            );
            assert_eq!(r.problems[0].1, dir.join("eins/a"));
        }
        // the second look can be ended as well
        let mut s = asked_about_a_copy(&dir);
        s.answer(true);
        nobody_asks(&mut s);
        assert!(s.go_ahead().is_none() && s.is_busy());
        assert!(s.stop_delete().is_none() && !s.is_busy() && s.go_ahead().is_none());
    }

    /// A search ends while the copies are looked at, and finds that the last ones of something else would go too.
    #[test]
    fn what_is_found_meanwhile_is_asked_about() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        ["neu/x", "neu/y"].iter().for_each(|name| write(dir.join(name), name.len()));
        std::fs::write(dir.join("neu/y"), "anders").unwrap();
        let mut s = asked_about_a_copy(&dir);
        s.ask(["eins/a", "neu"].iter().map(|name| id(&s, &dir, name)).collect(), Way::ForGood);
        settle(&mut s);
        assert_eq!((s.question().unwrap().lost, s.answer(true)), (0, None));
        let same = ["neu/x", "neu/y"].iter().map(|name| id(&s, &dir, name)).collect();
        s.invent_dups([s.groups().unwrap(), &[dups::Group { size: 5, ids: same }]].concat());
        s.news();
        until_ready(&mut s);
        assert!(s.go_ahead().is_none() && !s.is_busy());
        assert!(matches!(s.news()[..], [News::Asked]) && s.question().unwrap().lost == 1);
        assert_eq!(s.answer(true), None);
        until_ready(&mut s);
        in_time(&mut s);
        assert!(s.go_ahead().is_some());
    }

    /// Both would be right by itself, but not one after the other: each says that a copy stays.
    #[test]
    fn there_is_only_one_question() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        let mut s = asked_about_a_copy(&dir);
        s.ask(["zwei/b", "c"].iter().map(|name| id(&s, &dir, name)).collect(), Way::ForGood);
        assert!(s.question().is_none() && s.answer(true).is_none() && !s.is_busy());
        settle(&mut s);
        assert_eq!(s.question().unwrap().ids.len(), 2);
    }

    /// A drive that does not answer holds nobody up: the look at the copies goes on elsewhere, and until it is over nothing
    /// is deleted. It can be ended, and it may break off.
    #[test]
    fn nothing_goes_while_the_copies_are_looked_at() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        let mut s = asked_about_a_copy(&dir);
        let again = s.question.clone();
        assert_eq!(s.answer(true), None);
        assert_eq!((s.deleting(), s.is_checking()), (Some((Way::ForGood, 0, 1)), true));

        // instead of a drive that is gone
        let (drive, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        s.deleting.as_mut().unwrap().check = Some(Check { rx, stop: stop.clone() });
        for _ in 0..3 {
            assert!(s.news().is_empty() && s.go_ahead().is_none() && s.is_busy());
        }
        assert_eq!(s.stop_delete(), None);
        assert!(!s.is_busy() && stop.load(Relaxed), "the drive is asked no more");
        let none = Report { done: "Nichts wurde gelöscht.".into(), problems: Vec::new() };
        assert!(matches!(&s.news()[..], [News::Deleted(r)] if *r == none));
        let nothing = Checked { paths: Vec::new(), ids: Vec::new(), held: Vec::new(), at: Instant::now() };
        assert!(drive.send(nothing).is_err() && s.go_ahead().is_none());

        // also when it is through, but the program does not know yet
        s.question = again.clone();
        assert_eq!(s.answer(true), None);
        until_ready(&mut s);
        assert!(s.stop_delete().is_none() && s.go_ahead().is_none() && !s.is_busy());
        s.news();

        // after that it is up to the program
        s.question = again.clone();
        assert!(yes(&mut s).0.is_some());
        assert!(!s.is_checking());
        assert_eq!(s.stop_delete(), Some(Action::StopDelete));
        assert!(s.is_busy());
        s.deleted(Vec::new());
        assert!(settle(&mut s).iter().any(|n| matches!(n, News::Deleted(r) if *r == none)));

        s.question = again;
        assert_eq!(s.answer(true), None);
        let rx = background::run(|| panic!("on purpose"), || {});
        s.deleting.as_mut().unwrap().check = Some(Check { rx, stop });
        assert!(matches!(settle(&mut s)[..], [News::Failed(..)]));
        assert!(!s.is_busy() && s.go_ahead().is_none() && s.stop_delete().is_none());
        assert!(dir.join("eins/a").exists());
    }

    /// What has nothing to do with duplicates need not wait, and neither does a last copy that the person gives up.
    #[test]
    fn only_duplicates_wait() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        write(dir.join("allein"), 99);
        let mut s = asked_about_a_copy(&dir);
        for names in [&["allein"][..], &["eins/a", "zwei/b", "c"]] {
            s.ask(names.iter().map(|name| id(&s, &dir, name)).collect(), Way::ForGood);
            settle(&mut s);
            assert!(matches!(s.answer(true), Some(Action::Delete { .. })), "{names:?}");
            s.deleted(Vec::new());
            settle(&mut s);
        }
    }

    /// A copy is changed after the yes, but before anything is deleted.
    #[test]
    fn the_look_is_the_last_thing_before_deleting() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        let s = asked_about_a_copy(&dir);
        let tree = s.tree().unwrap().clone();
        let going = vec![id(&s, &dir, "eins/a")];
        let (lost, parted) = s.known.touched(&tree, &going);
        assert_eq!((lost, parted.len()), (0, 1));
        let look = || last_copies(tree.clone(), going.clone(), &parted, &eye(LOOK, Copy::is_as_before));
        assert_eq!((look().paths, look().held), (vec![dir.join("eins/a")], vec![]));
        ["zwei/b", "c"].iter().for_each(|f| write(dir.join(f), 7));
        let after = look();
        assert!(after.paths.is_empty() && after.ids.is_empty() && after.held[0].1 == dir.join("eins/a"));
    }

    fn eye(limit: Duration, is_there: impl Fn(&Copy) -> bool + Send + Sync + 'static) -> Look {
        Look { is_there: Arc::new(is_there), limit, stop: Arc::default() }
    }

    /// Thirty files in `a` and in `b`, one of them also in `c`, and what may go of those in `a`.
    fn what_goes(look: &Look) -> Checked {
        let mut b = tree::Builder::new(TOP);
        let [one, two, three] = ["a", "b", "c"].map(|name| b.add(0, name, tree::Kind::Folder, 0));
        let mut add = |i: u32, dir| b.add(dir, &format!("{i:02}"), tree::Kind::File(9), 0);
        let mut groups: Vec<_> =
            (0..30).map(|i| dups::Group { size: 9, ids: vec![add(i, one), add(i, two)] }).collect();
        groups[5].ids.push(add(5, three));
        let going = groups.iter().map(|g| g.ids[0]).collect();
        let checked = last_copies(Arc::new(b.build()), going, &groups, look);
        assert_eq!(checked.paths.len(), checked.ids.len());
        assert_eq!(checked.paths.len() + checked.held.len(), 30);
        checked
    }

    /// Runs it with more and more time until it is as it should be: a busy computer may stand still for longer than nobody
    /// may answer, and that says nothing.
    fn with_time(run: impl Fn(Duration) -> Checked, right: impl Fn(&Checked) -> bool) {
        let tries = [200, 2_000, 20_000].map(Duration::from_millis);
        let all = tries.iter().map(|&limit| run(limit));
        let wrong: Vec<_> = all.take_while(|checked| !right(checked)).map(|c| (c.paths, c.held)).collect();
        assert!(wrong.len() < tries.len(), "{wrong:?}");
    }

    /// All of them together take twice as long as nobody may answer.
    #[test]
    fn a_slow_drive_with_many_copies_is_waited_for() {
        let slow = |limit: Duration| {
            let one_at_a_time = std::sync::Mutex::new(());
            let since = Instant::now();
            let checked = what_goes(&eye(limit, move |_| {
                let _drive = one_at_a_time.lock().unwrap();
                std::thread::sleep(limit / 15);
                true
            }));
            assert!(since.elapsed() > limit, "that says nothing");
            checked
        };
        with_time(slow, |checked| checked.held.is_empty());
    }

    /// What is said of the one of this name that stays after all.
    fn why<'a>(checked: &'a Checked, name: &str) -> &'a str {
        checked.held.iter().find(|h| h.1.ends_with(name)).map_or("", |h| &h.0)
    }

    /// Without an answer nothing goes, but what was answered counts, if it still holds after the wait.
    #[test]
    fn only_what_was_answered_goes() {
        let silent = |limit| {
            let (end, drive) = mpsc::channel::<()>();
            let (drive, first) = (std::sync::Mutex::new(drive), AtomicBool::new(true));
            let checked = what_goes(&eye(limit, move |copy| {
                if copy.path.ends_with("07") || copy.path.ends_with("c/05") {
                    _ = drive.lock().unwrap().recv();
                }
                // this one is gone when it is asked for again
                let still = !copy.path.ends_with("09") || first.swap(false, Relaxed);
                still && !copy.path.ends_with("08") && !copy.path.ends_with("b/05")
            }));
            drop(end);
            checked
        };
        with_time(silent, |checked| {
            let unknown = ["05", "07"].iter().all(|name| why(checked, name).contains("ließ sich nicht prüfen"));
            let gone = ["08", "09"].iter().all(|name| why(checked, name).contains("fehlt oder wurde geändert"));
            unknown && gone && checked.paths.len() == 26
        });
    }

    /// Of the others nobody knows either which of them were asked for when it broke off.
    #[test]
    fn a_look_that_breaks_off_lets_nothing_unseen_go() {
        let checked = what_goes(&eye(LOOK, |copy| {
            assert!(!copy.path.ends_with("07"), "on purpose");
            !copy.path.ends_with("08")
        }));
        assert!(why(&checked, "07").contains("ließ sich nicht prüfen"), "{:?}", checked.held);
        assert!(!checked.paths.iter().any(|path| path.ends_with("08")));
    }

    /// The age counts from the last answer, and after a wait in vain nobody asks on.
    #[test]
    fn a_look_has_an_end() {
        let last = Arc::new(std::sync::Mutex::new(Instant::now()));
        let seen = last.clone();
        let checked = what_goes(&eye(LOOK, move |_| {
            *seen.lock().unwrap() = Instant::now();
            true
        }));
        assert!(checked.at >= *last.lock().unwrap());

        let ((end, drive), (tx, asked)) = (mpsc::channel::<()>(), mpsc::channel());
        let drive = std::sync::Mutex::new(drive);
        let look = eye(Duration::ZERO, move |_| {
            tx.send(()).unwrap();
            _ = drive.lock().unwrap().recv();
            true
        });
        assert!(what_goes(&look).paths.is_empty());
        drop((end, look));
        // until the last thread is through
        assert!(asked.iter().count() < 30);
    }

    /// Reading makes other entries out of the same files, and the yes would mean the old ones: it would take something else
    /// out of what is shown.
    #[test]
    fn reading_withdraws_the_question() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        let other = tempfile::tempdir().unwrap();
        let other = scan::tidy(other.path().to_str().unwrap());
        (0..7).for_each(|i| write(other.join(format!("{i}")), 9_000));
        type Read<'a> = &'a dyn Fn(&mut Session);
        let read: [(&str, Read); 4] = [
            ("something else", &|s| s.read(&other)),
            ("all of it", &|s| s.read_again(s.tree().unwrap().root)),
            ("a folder", &|s| s.read_again(id(s, &dir, "eins"))),
            ("what is new", &|s| {
                write(dir.join("eins/neu"), 5);
                s.go_to(&dir.join("eins/neu"));
            }),
        ];
        for (what, read) in read {
            // while the question stands there, and while it is still on its way
            for asked in [true, false] {
                _ = std::fs::remove_file(dir.join("eins/neu"));
                let mut s = asked_about_a_copy(&dir);
                if !asked {
                    s.answer(false);
                    s.ask(vec![id(&s, &dir, "eins/a")], Way::ForGood);
                }
                read(&mut s);
                assert!(s.question().is_none() && s.answer(true).is_none(), "{what}, {asked}");
                let news = settle(&mut s);
                assert!(s.question().is_none() && !s.is_busy(), "{what}, {asked}: {news:?}");
                assert!(!news.iter().any(|n| matches!(n, News::Asked)), "{what}, {asked}: {news:?}");
            }
        }
    }

    /// A program names a file, and nothing was read before.
    #[test]
    fn going_to_a_file_reads_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let dir = scan::tidy(dir.path().to_str().unwrap());
        write(dir.join("a/x"), 9_000);
        let mut s = session("");
        s.go_to(&dir.join("a/x"));
        let news = settle(&mut s);
        assert_eq!(s.tree().unwrap().path, dir.join("a"));
        assert!(news.iter().any(|n| matches!(n, News::Found(id) if s.tree().unwrap().name(*id) == "x")));
    }
}
