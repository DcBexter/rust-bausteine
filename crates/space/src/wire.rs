//! A tree on its way from one process of a program to another: a helper with administrator rights reads, and the window
//! without them shows. Whole drives have millions of entries, so it is numbers and names one after the other and no text:
//! 32 bytes per entry and its name, 60 MB for a drive with a million entries.
//!
//! Whoever receives trusts nothing it is told: what does not make a tree is an error and never a wrong one.

use crate::scan::Found;
use crate::tree::{DIR, NONE, Node, Part, SHARED, Tree};
use std::ffi::{OsStr, OsString};
use std::io::{self, BufWriter, Error, ErrorKind, Read, Write};
use std::path::PathBuf;

/// What it begins with. Another number for every change to what follows: the two programs may be of different age.
const BEGIN: [u8; 8] = *b"space\0\0\x01";
/// The name is no text, see `name_to`.
const ODD: u8 = 1;

impl Found {
    /// Writes all of it, for [`Found::receive`] at the other end.
    pub fn send(&self, to: &mut dyn Write) -> io::Result<()> {
        let mut to = BufWriter::with_capacity(1 << 20, to);
        let (tree, to) = (&self.tree, &mut to);
        to.write_all(&BEGIN)?;
        to.write_all(&[self.by_table as u8, self.admin as u8])?;
        long_to(to, self.note.as_deref().map(OsStr::new))?;
        long_to(to, Some(tree.path.as_os_str()))?;
        long_to(to, tree.real.as_ref().map(|real| real.as_os_str()))?;
        to.write_all(&(tree.len() as u32).to_le_bytes())?;
        to.write_all(&tree.root.to_le_bytes())?;
        for id in 0..tree.len() as u32 {
            let n = tree.node(id);
            // the sums are made again at the other end
            let below = |of: fn(&Node) -> u64| {
                tree.kids(id).iter().fold(of(n), |own, &kid| own.saturating_sub(of(tree.node(kid))))
            };
            let (name, odd) = name_to(tree.os_name(id));
            let (name, len) = u16::try_from(name.len()).map_or((&[][..], 0), |len| (&*name, len));
            let mut record = [0; 32];
            record[..8].copy_from_slice(&below(|n| n.size).to_le_bytes());
            record[8..16].copy_from_slice(&below(|n| n.alloc).to_le_bytes());
            record[16..20].copy_from_slice(&n.parent.to_le_bytes());
            record[20..24].copy_from_slice(&n.mtime.to_le_bytes());
            record[24..28].copy_from_slice(&if n.is(SHARED) { n.kids } else { NONE }.to_le_bytes());
            record[28..30].copy_from_slice(&len.to_le_bytes());
            record[30..].copy_from_slice(&[n.flags, odd]);
            to.write_all(&record)?;
            to.write_all(name)?;
        }
        to.flush()
    }

    /// Reads what [`Found::send`] wrote, and nothing after it. `from` should have a buffer: it is asked for every name.
    pub fn receive(from: &mut dyn Read) -> io::Result<Found> {
        if take::<8>(from)? != BEGIN {
            return Err(strange());
        }
        let [by_table, admin] = take(from)?;
        let note = long_from(from)?.map(|note| note.to_string_lossy().into_owned());
        let path: PathBuf = long_from(from)?.ok_or_else(strange)?.into();
        let real = long_from(from)?.map(PathBuf::from);
        let (count, root) = (u32::from_le_bytes(take(from)?), u32::from_le_bytes(take(from)?));
        if count >= NONE - 1 {
            return Err(strange());
        }
        let mut part = Part::default();
        let mut name = Vec::new();
        for _ in 0..count {
            let r: [u8; 32] = take(from)?;
            let four = |at: usize| u32::from_le_bytes([r[at], r[at + 1], r[at + 2], r[at + 3]]);
            let eight = |at: usize| u64::from(four(at)) | u64::from(four(at + 4)) << 32;
            name.resize(u16::from_le_bytes([r[28], r[29]]).into(), 0);
            from.read_exact(&mut name)?;
            let node = Node {
                size: eight(0),
                alloc: eight(8),
                parent: four(16),
                mtime: four(20),
                kids: if r[30] & SHARED == 0 { 0 } else { four(24) },
                flags: r[30],
                ..Default::default()
            };
            part.add(&name_from(&name, r[31])?, node);
        }
        if !makes_a_tree(&part.nodes, root) {
            return Err(strange());
        }
        let mut tree = Tree::build(part, root, path);
        tree.real = real;
        Ok(Found { tree, by_table: by_table != 0, admin: admin != 0, note })
    }
}

/// `Tree::build` and `Tree::other_names` count on this: whatever has something in it is a folder, and the names of one file
/// form a ring. Folders that lie in each other do no harm, as the root does not lead to them.
fn makes_a_tree(nodes: &[Node], root: u32) -> bool {
    let is_dir = |id: u32| nodes.get(id as usize).is_some_and(Node::is_dir);
    let mut named = vec![false; nodes.len()];
    let mut in_ring = |n: &Node| {
        // each is the next of exactly one: then going on leads back to where it began
        let next = nodes.get(n.kids as usize).is_some_and(|next| next.is(SHARED) && !next.is_dir());
        next && !std::mem::replace(&mut named[n.kids as usize], true)
    };
    is_dir(root)
        && nodes
            .iter()
            .all(|n| (n.parent == NONE || is_dir(n.parent)) && (!n.is(SHARED) || (n.flags & DIR == 0 && in_ring(n))))
}

fn strange() -> Error {
    ErrorKind::InvalidData.into()
}

fn take<const N: usize>(from: &mut dyn Read) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    from.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// A text or path that may be missing. No path is longer than 64 KB.
fn long_to(to: &mut impl Write, text: Option<&OsStr>) -> io::Result<()> {
    let Some(text) = text else { return to.write_all(&[u8::MAX, 0, 0]) };
    let (bytes, odd) = name_to(text);
    let len = u16::try_from(bytes.len()).map_err(|_| Error::from(ErrorKind::InvalidInput))?;
    to.write_all(&[odd])?;
    to.write_all(&len.to_le_bytes())?;
    to.write_all(&bytes)
}

fn long_from(from: &mut dyn Read) -> io::Result<Option<OsString>> {
    let [odd, a, b] = take(from)?;
    let mut bytes = vec![0; u16::from_le_bytes([a, b]).into()];
    from.read_exact(&mut bytes)?;
    if odd == u8::MAX { Ok(None) } else { name_from(&bytes, odd).map(|text| Some(text.into_owned())) }
}

/// The name as bytes that mean the same in every program, and whether it is `ODD`: how the standard library keeps those
/// of Windows that are no text is its own business, so they go as Windows has them.
#[cfg(windows)]
fn name_to(name: &OsStr) -> (std::borrow::Cow<'_, [u8]>, u8) {
    use std::os::windows::ffi::OsStrExt;
    match name.to_str() {
        Some(text) => (text.as_bytes().into(), 0),
        None => (name.encode_wide().flat_map(u16::to_le_bytes).collect::<Vec<u8>>().into(), ODD),
    }
}

#[cfg(windows)]
fn name_from(bytes: &[u8], odd: u8) -> io::Result<std::borrow::Cow<'_, OsStr>> {
    use std::os::windows::ffi::OsStringExt;
    if odd == ODD {
        let wide: Vec<u16> = bytes.as_chunks().0.iter().map(|&two| u16::from_le_bytes(two)).collect();
        return Ok(OsString::from_wide(&wide).into());
    }
    std::str::from_utf8(bytes).map(|text| OsStr::new(text).into()).map_err(|_| strange())
}

/// Linux takes every name for what it is.
#[cfg(target_os = "linux")]
fn name_to(name: &OsStr) -> (std::borrow::Cow<'_, [u8]>, u8) {
    (name.as_encoded_bytes().into(), 0)
}

#[cfg(target_os = "linux")]
fn name_from(bytes: &[u8], odd: u8) -> io::Result<std::borrow::Cow<'_, OsStr>> {
    use std::os::unix::ffi::OsStrExt;
    if odd == ODD { Err(strange()) } else { Ok(OsStr::from_bytes(bytes).into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::tests::{TOP, on_top, sample};
    use crate::tree::{Builder, CLOUD, DENIED, HIDDEN, JUNCTION, Kind, LINK};

    fn sent(found: &Found) -> Vec<u8> {
        let mut bytes = Vec::new();
        found.send(&mut bytes).unwrap();
        bytes
    }

    fn found(tree: Tree) -> Found {
        Found { tree, by_table: true, admin: true, note: Some("Grund".into()) }
    }

    /// Everything anybody can see of an entry: its name, its numbers, what is in it and its other names.
    type Look = (OsString, [u64; 8], Vec<u32>, Vec<u32>);

    fn looks(t: &Tree) -> Vec<Look> {
        let one = |id: u32| {
            let n = t.node(id);
            let numbers = [n.size, n.alloc, n.files as u64, n.dirs as u64, n.mtime as u64, n.flags as u64];
            let ext = t.exts.get(n.ext as usize).map_or(0, |e| e.name.len() as u64);
            let [a, b, c, d, e, f] = numbers;
            let others = t.other_names(id).collect();
            (t.os_name(id).into(), [a, b, c, d, e, f, n.parent as u64, ext], t.kids(id).to_vec(), others)
        };
        (0..t.len() as u32).map(one).collect()
    }

    #[test]
    fn what_arrives_is_what_was_sent() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        std::fs::create_dir_all(at("a/tief")).unwrap();
        std::fs::write(at("a/tief/groß.BIN"), vec![1; 100_000]).unwrap();
        std::fs::write(at("a/ein"), vec![1; 50_000]).unwrap();
        for name in ["zwei", "a/drei"] {
            std::fs::hard_link(at("a/ein"), at(name)).unwrap();
        }
        let read = crate::scan::scan(dir.path(), false, &Default::default()).unwrap();
        assert_eq!((0..read.tree.len() as u32).filter(|&i| read.tree.node(i).is(LINK)).count(), 2);

        let mut b = Builder::new(TOP);
        let locked = b.add(0, "zu", Kind::Folder, 7);
        b.flag(locked, DENIED | HIDDEN);
        let cloud = b.add(0, "wolke", Kind::File(9), 8);
        b.flag(cloud, CLOUD);
        let link = b.add(0, "zeiger", Kind::Folder, 9);
        b.flag(link, JUNCTION);
        for one in [found(sample()), found(b.build()), Found { note: None, admin: false, ..read }] {
            let mut bytes = sent(&one);
            // whatever comes after it is for somebody else
            bytes.extend(b"rest");
            let mut from = &bytes[..];
            let two = Found::receive(&mut from).unwrap();
            assert_eq!(from, b"rest");
            assert_eq!((two.by_table, two.admin, &two.note), (one.by_table, one.admin, &one.note));
            assert_eq!((&two.tree.path, &two.tree.real), (&one.tree.path, &one.tree.real));
            assert_eq!(looks(&two.tree), looks(&one.tree));
            assert_eq!(two.tree.denied(), one.tree.denied());
        }
    }

    #[test]
    fn names_that_are_no_text() {
        #[cfg(windows)]
        let odd: OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0xD800, 0x41]);
        #[cfg(target_os = "linux")]
        let odd: OsString = std::os::unix::ffi::OsStringExt::from_vec(b"\xFFA".to_vec());
        let mut part = Part::default();
        part.add(OsStr::new(""), Node { parent: NONE, flags: DIR, ..Default::default() });
        part.add(&odd, Node::default());
        let two = Found::receive(&mut &sent(&found(Tree::build(part, 0, on_top("a").join(&odd))))[..]).unwrap();
        assert_eq!((two.tree.os_name(1), &two.tree.path), (&*odd, &on_top("a").join(&odd)));
    }

    /// Wherever it breaks off and whatever is wrong in it: an error, or a tree that can be used, but never a crash.
    #[test]
    fn nonsense_does_no_harm() {
        let mut b = Builder::new(TOP);
        let a = b.add(0, "a", Kind::Folder, 0);
        for name in ["x", "y"] {
            b.add(a, name, Kind::File(5), 0);
        }
        let mut part = b.into_part();
        crate::tree::join_names(&mut part, 0, vec![(7, 2), (7, 3)]);
        let good = sent(&found(Tree::build(part, 0, TOP.into())));
        assert_eq!(Found::receive(&mut &good[..]).unwrap().tree.other_names(2).collect::<Vec<_>>(), [3]);
        for end in 0..good.len() {
            assert!(Found::receive(&mut &good[..end]).is_err(), "{end}");
        }
        let mut refused = 0;
        for at in 0..good.len() {
            for new in [0, 1, 2, 3, 0x7F, 0x80, 0xFF] {
                let mut bad = good.clone();
                bad[at] = new;
                let Ok(found) = Found::receive(&mut &bad[..]) else {
                    refused += 1;
                    continue;
                };
                let mut t = found.tree;
                (0..t.len() as u32).for_each(|id| assert!(t.other_names(id).count() < t.len()));
                assert!(t.below(t.root).count() <= t.len());
                t.remove(&[t.kids(t.root).first().copied().unwrap_or(t.root)]);
            }
        }
        assert!(refused > 100, "{refused}");
    }
}
