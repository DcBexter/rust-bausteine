//! Finds files with the same content: first by size, then by their beginning, at last by all of it.

use crate::background;
use crate::search::Order;
use crate::sys::{long_path, spinning};
use crate::tree::{CLOUD, GONE, JUNCTION, LINK, Tree, add_name};
use rayon::prelude::*;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, mpsc};

const HEAD: u64 = 64 << 10;

thread_local! {
    // a new one for each file took a fifth of the whole search when the files are small
    static BUF: RefCell<Vec<u8>> = RefCell::new(vec![0; HEAD as usize]);
}

#[derive(Default)]
pub struct Progress {
    pub read: AtomicU64,
    pub total: AtomicU64,
    /// Set this to end it early. What was found until then does not count.
    pub stop: AtomicBool,
}

/// Files that are all the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub size: u64,
    pub ids: Vec<u32>,
}

impl Group {
    /// What deleting all but one would bring.
    pub fn spare(&self) -> u64 {
        self.size.saturating_mul((self.ids.len() as u64).saturating_sub(1))
    }

    /// The files that can go when the newest one stays.
    pub fn all_but_newest(&self, tree: &Tree) -> impl Iterator<Item = u32> + '_ {
        let keep = self.ids.iter().copied().max_by_key(|&i| (tree.node(i).mtime, Reverse(i)));
        self.ids.iter().copied().filter(move |&i| Some(i) != keep)
    }

    /// These files of the group. One always stays.
    pub fn which(&self, tree: &Tree, which: Which) -> Vec<u32> {
        match which {
            Which::ButNewest => self.all_but_newest(tree).collect(),
            Which::ButOldest => {
                let keep = self.ids.iter().copied().min_by_key(|&i| (tree.node(i).mtime, i));
                self.ids.iter().copied().filter(|&i| Some(i) != keep).collect()
            }
            Which::In(folder) => {
                let mut inside = self.ids.clone();
                inside.retain(|&i| tree.up(i).any(|a| a == folder));
                if inside.len() < self.ids.len() { inside } else { Vec::new() }
            }
        }
    }
}

/// Which files of a group may go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    ButNewest,
    ButOldest,
    /// Those in this folder, when there is a copy outside of it.
    In(u32),
}

/// A folder with duplicates that have a copy outside of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spare {
    pub folder: u32,
    pub files: u64,
    pub size: u64,
}

/// So many files could go, and what that would bring.
pub fn spare(groups: &[Group]) -> (u64, u64) {
    let add =
        |sum: (u64, u64), g: &Group| (sum.0 + (g.ids.len() as u64).saturating_sub(1), sum.1.saturating_add(g.spare()));
    groups.iter().fold((0, 0), add)
}

/// The folders where `Which::In` finds something, the most bytes first.
pub fn spare_folders(tree: &Tree, groups: &[Group]) -> Vec<Spare> {
    let mut sums: HashMap<u32, (u64, u64)> = HashMap::new();
    for g in groups {
        let mut inside: HashMap<u32, u64> = HashMap::new();
        for a in g.ids.iter().flat_map(|&i| tree.up(i).skip(1)) {
            *inside.entry(a).or_default() += 1;
        }
        for (a, n) in inside.into_iter().filter(|&(_, n)| n < g.ids.len() as u64) {
            let sum = sums.entry(a).or_default();
            *sum = (sum.0 + n, sum.1.saturating_add(g.size.saturating_mul(n)));
        }
    }
    // a folder that has them all in a single one of its own would only be there twice
    let twice: HashSet<u32> = sums
        .iter()
        .map(|(&a, sum)| (tree.node(a).parent, sum))
        .filter(|(p, sum)| sums.get(p) == Some(sum))
        .map(|x| x.0)
        .collect();
    let all = sums.into_iter().filter(|(a, _)| !twice.contains(a));
    let mut all: Vec<Spare> = all.map(|(folder, (files, size))| Spare { folder, files, size }).collect();
    all.sort_by_key(|s| (Reverse(s.size), s.folder));
    all
}

/// All that was ever found in a tree. No file is in two groups, and in some only one is left: a file that is the last of
/// its kind must not go without a question, so nothing of this is forgotten as long as the tree is there.
#[derive(Clone, Debug, Default)]
pub(crate) struct Known {
    /// As the last search found them; `None` before the first one.
    pub shown: Option<Vec<Group>>,
    pub unlisted: Vec<Group>,
    pub order: Order,
}

/// The groups some files were in, and whether these were shown.
pub(crate) type Were = Vec<(Group, bool)>;

impl Known {
    pub fn all(&self) -> impl Iterator<Item = &Group> {
        self.shown.iter().flatten().chain(&self.unlisted)
    }

    /// Of how many groups no file would be left, and those of which some go and others stay. Files also go with a folder
    /// they lie in.
    pub fn touched(&self, tree: &Tree, going: &[u32]) -> (usize, Vec<Group>) {
        let (mut lost, mut parted) = (0, Vec::new());
        if self.all().next().is_none() {
            return (lost, parted);
        }
        // Marked from above, as a window waits for this: there are far more files in groups than such that go, and from
        // each it would be a long way up.
        let mut goes = vec![false; tree.len()];
        going.iter().flat_map(|&i| tree.below(i)).for_each(|i| goes[i as usize] = true);
        for g in self.all() {
            match g.ids.iter().filter(|&&i| goes[i as usize]).count() {
                0 => {}
                n if n == g.ids.len() => lost += 1,
                _ => parted.push(g.clone()),
            }
        }
        (lost, parted)
    }

    /// Takes in what a search found, also when entries went or were read again since it began. Of files it does not name,
    /// as they are smaller than it was told to look for or could not be read, it says nothing: what was known stays.
    pub fn found(&mut self, tree: &Tree, mut new: Vec<Group>) {
        follow(tree, &mut new);
        let named: HashSet<u32> = new.iter().flat_map(|g| g.ids.iter().copied()).collect();
        self.unlisted.extend(self.shown.replace(new).into_iter().flatten());
        self.unlisted.iter_mut().for_each(|g| g.ids.retain(|i| !named.contains(i)));
        self.went(tree);
    }

    /// To be called when entries went.
    pub fn went(&mut self, tree: &Tree) {
        for g in self.shown.iter_mut().flatten().chain(&mut self.unlisted) {
            g.ids.retain(|&i| !tree.node(i).is(GONE));
        }
        // a file that is left alone is no duplicate any more, but the last one
        self.unlisted.extend(self.shown.iter_mut().flat_map(|groups| groups.extract_if(.., |g| g.ids.len() < 2)));
        self.unlisted.retain(|g| !g.ids.is_empty());
        self.sort(tree);
    }

    /// To be called when entries were read again.
    pub fn read_again(&mut self, tree: &Tree) {
        self.shown.iter_mut().chain([&mut self.unlisted]).for_each(|groups| follow(tree, groups));
        self.went(tree);
    }

    /// To be asked before entries go: the groups they or files in them are in.
    pub fn were(&self, tree: &Tree, going: &[u32]) -> Were {
        let going: HashSet<u32> = going.iter().copied().collect();
        let touched = |g: &&Group| g.ids.iter().any(|&i| tree.up(i).any(|a| going.contains(&a)));
        let shown = self.shown.iter().flatten().filter(touched).map(|g| (g.clone(), true));
        shown.chain(self.unlisted.iter().filter(touched).map(|g| (g.clone(), false))).collect()
    }

    /// To be called when entries came back that were in these groups.
    pub fn came_back(&mut self, tree: &Tree, before: &Were) {
        let known: HashSet<u32> = self.all().flat_map(|g| g.ids.iter().copied()).collect();
        let is_back = |i: &u32| !tree.node(*i).is(GONE) && !known.contains(i);
        let mut back: Vec<Vec<u32>> =
            before.iter().map(|(g, _)| g.ids.iter().copied().filter(is_back).collect()).collect();
        let was_in: HashMap<u32, usize> =
            before.iter().enumerate().flat_map(|(at, (g, _))| g.ids.iter().map(move |&i| (i, at))).collect();
        let searched = self.shown.is_some();
        let shown = self.shown.take().into_iter().flatten().map(|g| (g, true));
        let mut all: Were = shown.chain(std::mem::take(&mut self.unlisted).into_iter().map(|g| (g, false))).collect();
        // to those that stayed
        for (g, shown) in &mut all {
            if let Some(&at) = g.ids.iter().find_map(|i| was_in.get(i))
                && !back[at].is_empty()
            {
                g.ids.append(&mut back[at]);
                g.ids.sort_unstable();
                *shown |= before[at].1;
            }
        }
        // or, when none stayed, among themselves
        let alone = before.iter().zip(back).filter(|(_, ids)| !ids.is_empty());
        all.extend(alone.map(|((g, shown), ids)| (Group { size: g.size, ids }, *shown)));
        let (shown, unlisted): (Were, Were) =
            all.into_iter().partition(|(g, shown)| *shown && searched && g.ids.len() > 1);
        self.shown = searched.then(|| shown.into_iter().map(|g| g.0).collect());
        self.unlisted = unlisted.into_iter().map(|g| g.0).collect();
        self.sort(tree);
    }

    /// Sorts the files of each group, and the groups by their first file. By what they take up, a group counts with what
    /// deleting all but one would bring.
    pub fn sort(&mut self, tree: &Tree) {
        let (order, Some(groups)) = (self.order, &mut self.shown) else { return };
        if order.by == Order::default().by {
            groups.iter_mut().for_each(|g| g.ids.sort_unstable());
            in_order(groups);
            if order.up {
                groups.reverse();
            }
        } else {
            let compare = order.comparer(tree);
            groups.par_iter_mut().for_each(|g| g.ids.sort_unstable_by(|&a, &b| compare(a, b)));
            groups.par_sort_unstable_by(|a, b| compare(a.ids[0], b.ids[0]));
        }
    }
}

/// What brings the most first.
fn in_order(groups: &mut [Group]) {
    groups.sort_by_key(|g| (Reverse(g.spare()), g.ids[0]));
}

/// Files of a folder that was read again have new numbers. Those that went or are different by now drop out.
fn follow(tree: &Tree, groups: &mut [Group]) {
    let went = |i: &u32| tree.node(*i).is(GONE);
    let mut all = groups.iter().flat_map(|g| g.ids.iter().copied()).filter(went).peekable();
    if all.peek().is_none() {
        return;
    }
    let now = tree.successors(all);
    let as_before = |i: u32, new: u32| {
        let (a, b) = (tree.node(i), tree.node(new));
        !b.is_dir() && (a.size, a.mtime) == (b.size, b.mtime)
    };
    for g in groups.iter_mut().filter(|g| g.ids.iter().any(went)) {
        let new = |i| if went(&i) { now.get(&i).copied().filter(|&new| as_before(i, new)) } else { Some(i) };
        g.ids = g.ids.iter().copied().filter_map(new).collect();
    }
}

/// Searching in a thread of its own. `rx` is closed without an answer when the search broke off.
pub struct Job {
    pub p: Arc<Progress>,
    pub rx: mpsc::Receiver<Vec<Group>>,
}

/// A file to be compared.
#[derive(Clone, Copy)]
struct File {
    id: u32,
    /// Place in `Paths::folders`.
    folder: u32,
    /// Where its name begins in `Paths::names`.
    name: u32,
    name_len: u16,
}

/// Where the files lie, without the tree: a search takes minutes, and as long as it held the tree, everything that is
/// deleted meanwhile would have to copy it. A whole path for each file took more memory than the tree.
#[derive(Default)]
struct Paths {
    folders: Vec<OsString>,
    names: Vec<u8>,
}

impl Paths {
    fn of(&self, f: File) -> PathBuf {
        let mut path = self.folders[f.folder as usize].clone();
        let name = &self.names[f.name as usize..][..f.name_len as usize];
        // SAFETY: `same_size` put whole names from `Tree::name_bytes` there, which come from `as_encoded_bytes` in this very
        // program, and `name` and `name_len` say where one of them lies
        add_name(&mut path, unsafe { OsStr::from_encoded_bytes_unchecked(name) });
        path.into()
    }
}

/// Files of the same size.
type Alike = (u64, Vec<File>);

/// Looks at files of `at_least` so many bytes, and calls `wake` when it is over. Has threads of its own: a window sorts and
/// draws with those all share, and would stand still until the search is over.
pub fn start(tree: Arc<Tree>, at_least: u64, wake: impl Fn() + Send + 'static) -> Job {
    let root = tree.root;
    start_in(tree, root, at_least, wake)
}

/// As `start`, but compares only the files in the folder `within` and below it.
pub fn start_in(tree: Arc<Tree>, within: u32, at_least: u64, wake: impl Fn() + Send + 'static) -> Job {
    start_by(rayon::ThreadPoolBuilder::new, tree, within, at_least, wake)
}

fn start_by(
    pool: fn() -> rayon::ThreadPoolBuilder,
    tree: Arc<Tree>,
    within: u32,
    at_least: u64,
    wake: impl Fn() + Send + 'static,
) -> Job {
    let p = Arc::new(Progress::default());
    let progress = p.clone();
    let work = move || {
        // a drive with a moving head reads one file after the other
        let threads = if spinning(&tree.path) { 1 } else { 0 };
        let pool = pool().num_threads(threads).build();
        let work = || {
            let (todo, paths) = same_size(&tree, within, at_least);
            // deleting in the meantime would have to copy the tree
            drop(tree);
            find(todo, &paths, &progress)
        };
        match pool {
            Ok(pool) => pool.install(work),
            // the system gives no more threads: then those that all share have to do it
            Err(_) => work(),
        }
    };
    Job { p, rx: background::run(work, wake) }
}

fn same_size(tree: &Tree, within: u32, at_least: u64) -> (Vec<Alike>, Paths) {
    // Further names of the same file take up nothing, a link is not the file it leads to, and what is not all on this
    // computer would have to be downloaded.
    let mut list: Vec<u32> = tree
        .files()
        .filter(|&i| {
            let n = tree.node(i);
            let here = if n.is(CLOUD) { n.alloc >= n.size } else { n.alloc > 0 || n.size < 4096 };
            n.size >= at_least.max(1)
                && !n.is(LINK | JUNCTION)
                && here
                && (within == tree.root || tree.up(i).any(|a| a == within))
        })
        .collect();
    list.par_sort_unstable_by_key(|&i| (tree.node(i).size, i));
    let same = list.chunk_by(|&a, &b| tree.node(a).size == tree.node(b).size).filter(|g| g.len() > 1);
    let (mut paths, mut places) = (Paths::default(), HashMap::new());
    let mut file = |&id: &u32| {
        let folder = *places.entry(tree.node(id).parent).or_insert_with_key(|&folder| {
            paths.folders.push(tree.path_of(folder).into());
            paths.folders.len() as u32 - 1
        });
        // all names of a tree have room in 32 bits
        let (name, bytes) = (paths.names.len() as u32, tree.name_bytes(id));
        paths.names.extend_from_slice(bytes);
        File { id, folder, name, name_len: bytes.len() as u16 }
    };
    let same = same.map(|g| (tree.node(g[0]).size, g.iter().map(&mut file).collect())).collect();
    (same, paths)
}

fn find(todo: Vec<Alike>, paths: &Paths, p: &Progress) -> Vec<Group> {
    let sum = |v: &[Alike], most: u64| {
        v.iter().map(|(s, f)| s.min(&most).saturating_mul(f.len() as u64)).fold(0, u64::saturating_add)
    };
    p.total.store(sum(&todo, HEAD), Relaxed);
    let close = split(todo, paths, HEAD, p);
    let (done, open): (Vec<_>, Vec<_>) = close.into_iter().partition(|g| g.0 <= HEAD);
    p.total.fetch_add(sum(&open, u64::MAX), Relaxed);
    let all = done.into_iter().chain(split(open, paths, u64::MAX, p));
    let mut all: Vec<Group> = all.map(|(size, f)| Group { size, ids: f.into_iter().map(|f| f.id).collect() }).collect();
    in_order(&mut all);
    all
}

/// Divides each group by the first `most` bytes of its files. Files that cannot be read drop out.
fn split(todo: Vec<Alike>, paths: &Paths, most: u64, p: &Progress) -> Vec<Alike> {
    todo.into_par_iter()
        .flat_map_iter(|(size, files)| {
            let sums: Vec<_> = files.par_iter().map(|f| sum_of(&paths.of(*f), most, p)).collect();
            let mut by: HashMap<[u8; 32], Vec<File>> = HashMap::new();
            for (f, s) in files.into_iter().zip(sums) {
                if let Some((s, len)) = s
                    && len == size.min(most)
                {
                    by.entry(s).or_default().push(f);
                }
            }
            by.into_values().filter(|v| v.len() > 1).map(move |v| (size, v))
        })
        .collect()
}

fn sum_of(path: &Path, most: u64, p: &Progress) -> Option<([u8; 32], u64)> {
    if p.stop.load(Relaxed) {
        return None;
    }
    let mut f = std::fs::File::open(long_path(path)).ok()?.take(most);
    let mut h = blake3::Hasher::new();
    let mut len = 0;
    BUF.with_borrow_mut(|buf| {
        loop {
            let n = f.read(buf).ok()?;
            if n == 0 {
                return Some((*h.finalize().as_bytes(), len));
            }
            if p.stop.load(Relaxed) {
                return None;
            }
            h.update(&buf[..n]);
            len += n as u64;
            p.read.fetch_add(n as u64, Relaxed);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{Builder, Kind};

    #[test]
    fn only_the_same_content_counts() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        std::fs::create_dir_all(dir.join("b")).unwrap();
        let big = vec![7u8; 200_000];
        let mut other = big.clone();
        other[199_999] = 8;
        for (name, data) in [("eins", &big), ("b/zwei", &big), ("anders", &other), ("b/drei", &big)] {
            std::fs::write(dir.join(name), data).unwrap();
        }
        std::fs::write(dir.join("k1"), "gleich").unwrap();
        std::fs::write(dir.join("k2"), "gleich").unwrap();
        // the same file by another name is no copy: deleting it frees nothing
        std::fs::hard_link(dir.join("k1"), dir.join("b/k1")).unwrap();
        std::fs::hard_link(dir.join("eins"), dir.join("b/eins")).unwrap();
        let t = Arc::new(crate::scan::scan(dir, false, &Default::default()).unwrap().tree);
        // the threads all share are busy, and the search does not need them
        let hold = Arc::new(std::sync::Mutex::new(()));
        let held = hold.lock().unwrap();
        for _ in 0..rayon::current_num_threads() {
            let hold = hold.clone();
            rayon::spawn(move || drop(hold.lock()));
        }
        let job = start(t.clone(), 1, || {});
        let found = job.rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        drop(held);
        assert_eq!(found.iter().map(|g| (g.size, g.ids.len())).collect::<Vec<_>>(), [(200_000, 3), (6, 2)]);
        assert_eq!(found[0].spare(), 400_000);
        assert_eq!(job.p.read.load(Relaxed), job.p.total.load(Relaxed));
        assert_eq!(start(t.clone(), 1000, || {}).rx.recv().unwrap().len(), 1);
        // in a folder only what lies in it is compared: of the small files there is just one
        let b = t.find(&[dir.join("b")])[0].unwrap();
        let found = start_in(t.clone(), b, 1, || {}).rx.recv().unwrap();
        assert_eq!(found.iter().map(|g| (g.size, g.ids.len())).collect::<Vec<_>>(), [(200_000, 2)]);
        assert!(found[0].ids.iter().all(|&i| t.node(i).parent == b));
    }

    /// The system can refuse more threads, and that does not mean that there are no duplicates.
    #[test]
    fn without_threads_of_its_own_it_searches_all_the_same() {
        let dir = tempfile::tempdir().unwrap();
        ["a", "b"].iter().for_each(|name| std::fs::write(dir.path().join(name), "gleich").unwrap());
        let tree = Arc::new(crate::scan::scan(dir.path(), false, &Default::default()).unwrap().tree);
        let none = || rayon::ThreadPoolBuilder::new().stack_size(usize::MAX / 2);
        assert!(none().num_threads(1).build().is_err());
        assert_eq!(start_by(none, tree, 0, 1, || {}).rx.recv().unwrap().len(), 1);
    }

    /// Desktop ─ Noten (a, b), Noten-pdfs ─ Klassik (a, b), and one file twice in Klassik only.
    #[test]
    fn marking_by_folder_leaves_a_copy_elsewhere() {
        let mut b = Builder::new("X:");
        let [scores, pdfs] = ["Noten", "Noten-pdfs"].map(|name| b.add(0, name, Kind::Folder, 0));
        let classic = b.add(pdfs, "Klassik", Kind::Folder, 0);
        let files = [(scores, "a", 1), (classic, "a", 2), (scores, "b", 7), (classic, "b", 7)];
        let files = files.into_iter().chain([(classic, "c", 1), (classic, "c", 2)]);
        let ids: Vec<u32> = files.map(|(dir, name, time)| b.add(dir, name, Kind::File(5), time)).collect();
        assert_eq!(ids, [4, 5, 6, 7, 8, 9]);
        let tree = b.build();
        let groups = [[4, 5], [6, 7], [8, 9]].map(|ids| Group { size: 5, ids: ids.into() });
        let marked = |which| -> Vec<u32> { groups.iter().flat_map(|g| g.which(&tree, which)).collect() };
        assert_eq!(marked(Which::ButNewest), [4, 7, 8]);
        assert_eq!(marked(Which::ButOldest), [5, 7, 9]);
        assert_eq!([1, 2, 3].map(|folder| marked(Which::In(folder))), [[4, 6], [5, 7], [5, 7]]);
        assert!(marked(Which::In(0)).is_empty());
        // neither the one with all copies in it nor the same files twice
        let folders = spare_folders(&tree, &groups);
        assert_eq!(folders, [1, 3].map(|folder| Spare { folder, files: 2, size: 10 }));
        assert_eq!(spare(&groups), (3, 15));
    }

    #[test]
    fn groups_alike_keep_their_order() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..20u8 {
            std::fs::write(dir.path().join(format!("{i:02}")), [i % 10; 9]).unwrap();
        }
        let t = crate::scan::scan(dir.path(), false, &Default::default()).unwrap().tree;
        let found = start(Arc::new(t), 1, || {}).rx.recv().unwrap();
        assert!(found.len() == 10 && found.is_sorted_by_key(|g| g.ids[0]), "{found:?}");
    }

    /// Of a newer search counts what it says, and of the files it does not name what was known before.
    #[test]
    fn what_was_found_adds_up() {
        let files = |files: &[(&str, u32)]| {
            let mut b = Builder::new("X:");
            files.iter().for_each(|&(name, time)| _ = b.add(0, name, Kind::File(5), time));
            b.build()
        };
        let mut tree = files(&[("a", 1), ("b", 1), ("c", 1), ("d", 1)]);
        let mut known = Known::default();
        let group = |ids: &[u32]| vec![Group { size: 5, ids: ids.into() }];
        let lost =
            |k: &Known, tree: &Tree| [&[1][..], &[1, 2], &[1, 2, 3], &[3, 4]].map(|going| k.touched(tree, going).0);
        assert_eq!(lost(&known, &tree), [0; 4]);
        for (found, want) in [
            (group(&[1, 2, 3]), [0, 0, 1, 0]),
            // the first one could not be read this time
            (group(&[2, 3]), [1, 1, 2, 0]),
            (Vec::new(), [1, 1, 2, 0]),
            // the third one is another file by now
            (group(&[3, 4]), [1, 2, 2, 1]),
            (group(&[1, 2, 3, 4]), [0; 4]),
        ] {
            known.found(&tree, found);
            assert_eq!(lost(&known, &tree), want);
        }
        // of what went while the search ran one is left, and it is no duplicate
        tree.remove(&[2, 3]);
        known.went(&tree);
        known.found(&tree, group(&[1, 2, 3]));
        assert_eq!(lost(&known, &tree), [1, 1, 1, 1]);
        assert!(known.shown.as_ref().is_some_and(Vec::is_empty));
        // read again: the one that is as before is still known by its new number, the other is a different file
        assert!(tree.replace(0, files(&[("d", 2), ("a", 1)])));
        known.read_again(&tree);
        let [a, d] = ["a", "d"].map(|name| tree.find(&[PathBuf::from("X:/").join(name)])[0].unwrap());
        assert_eq!([known.touched(&tree, &[a]).0, known.touched(&tree, &[d]).0], [1, 0]);
    }

    #[test]
    fn groups_are_sorted_by_their_first_file() {
        use crate::search::By;
        // the big ones bring less, as there are only two of them
        let mut b = Builder::new("X:");
        for (name, size) in [("m", 5), ("z", 5), ("n", 5), ("c", 8), ("b", 8)] {
            b.add(0, name, Kind::File(size), 0);
        }
        let tree = b.build();
        let groups = vec![Group { size: 5, ids: vec![1, 2, 3] }, Group { size: 8, ids: vec![4, 5] }];
        let mut known = Known { shown: Some(groups), ..Default::default() };
        for (by, up, wanted) in [
            (By::Name, true, [5, 4, 1, 3, 2]),
            (By::Name, false, [2, 3, 1, 4, 5]),
            (By::Size, false, [4, 5, 1, 2, 3]),
            (By::Size, true, [1, 2, 3, 4, 5]),
            (By::Alloc, false, [1, 2, 3, 4, 5]),
            (By::Alloc, true, [4, 5, 1, 2, 3]),
        ] {
            known.order = Order { by, up };
            known.sort(&tree);
            let now: Vec<u32> = known.shown.iter().flatten().flat_map(|g| g.ids.clone()).collect();
            assert_eq!(now, wanted, "{by:?} {up}");
        }
    }

    /// The groups by the folder of their first file, those in the same one by name.
    #[test]
    fn groups_are_sorted_by_folders() {
        use crate::search::By;
        let mut b = Builder::new("X:");
        let c = b.add(0, "c", Kind::Folder, 0);
        let deep = b.add(c, "a", Kind::Folder, 0);
        let d = b.add(0, "D", Kind::Folder, 0);
        let ids = [(d, "x"), (deep, "z"), (c, "y"), (0, "q"), (c, "b"), (d, "a")];
        let ids = ids.map(|(dir, name)| b.add(dir, name, Kind::File(5), 0));
        let tree = b.build();
        let names = |known: &Known| -> Vec<String> {
            known.shown.iter().flatten().flat_map(|g| g.ids.iter().map(|&i| tree.name(i).into())).collect()
        };
        let groups = ids.chunks(2).map(|ids| Group { size: 5, ids: ids.to_vec() }).collect();
        let mut known = Known { shown: Some(groups), ..Default::default() };
        for (up, wanted) in [(true, ["q", "y", "b", "a", "z", "x"]), (false, ["a", "b", "x", "z", "y", "q"])] {
            known.order = Order { by: By::Folder, up };
            known.sort(&tree);
            assert_eq!(names(&known), wanted, "{up}");
        }
    }

    /// Opening them would fetch them.
    #[test]
    fn what_lies_in_a_cloud_is_not_opened() {
        let mut b = Builder::new("X:");
        let ids = ["a", "b", "c", "d"].map(|name| b.add(0, name, Kind::File(100), 0));
        ids[..2].iter().for_each(|&i| b.flag(i, CLOUD));
        let mut t = b.build();
        let names = |t: &Tree| same_size(t, 0, 1).0.iter().map(|g| g.1.len()).collect::<Vec<_>>();
        assert_eq!(names(&t), [4]);
        t.empty(ids[0]);
        t.empty(ids[2]);
        assert_eq!(names(&t), [3], "a small file in the file table takes up nothing and is here all the same");
    }
}
