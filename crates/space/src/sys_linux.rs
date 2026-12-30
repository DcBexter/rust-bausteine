//! What Linux says about drives, rights and times.

use crate::scan::{self, Drive};
pub use files::{Mount, mounts};
use std::collections::BTreeSet;
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// Where drives are mounted that have answered.
static ROOTS: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// What lies on a device, but is a part of the system or of a program.
const SYSTEM: [&str; 6] = ["/boot", "/efi", "/snap", "/var", "/usr", "/etc"];

/// Folders below `root` on another file system that belong to this drive all the same: the subvolumes of btrfs, each of
/// which is mounted by itself. Snapshots do not, they show the same files again. Those on the way come first.
pub fn same_drive(all: Vec<Mount>, root: &Path) -> Vec<PathBuf> {
    let deepest = all.iter().filter(|m| root.starts_with(&m.dir)).max_by_key(|m| m.dir.as_os_str().len());
    let Some(source) = deepest.filter(|m| m.system == "btrfs").map(|m| m.source.clone()) else { return Vec::new() };
    let below = |m: &Mount| m.source == source && m.dir != root && m.dir.starts_with(root) && !is_snapshots(&m.dir);
    let mut found: Vec<PathBuf> = all.into_iter().filter(below).map(|m| m.dir).collect();
    found.sort();
    found
}

/// Where snapper keeps them.
pub fn is_snapshots(dir: &Path) -> bool {
    dir.ends_with(".snapshots")
}

/// The mounts that are drives for a person, each device once.
fn for_people(all: Vec<Mount>) -> Vec<Mount> {
    let mut out: Vec<Mount> = Vec::new();
    for m in all {
        let device = m.source.starts_with("/dev/") && m.system != "squashfs" || m.system == "zfs";
        let hidden = SYSTEM.iter().any(|s| m.dir.starts_with(s))
            || m.dir.starts_with("/run") && !m.dir.starts_with("/run/media")
            || m.dir.starts_with("/mnt/wslg");
        let wanted = m.dir == Path::new("/") || (device || m.is_network()) && !hidden;
        if wanted {
            match out.iter_mut().find(|o| o.source == m.source && device) {
                // the same device a second time: the shorter way is the drive itself
                Some(o) if m.dir.as_os_str().len() < o.dir.as_os_str().len() => *o = m,
                Some(_) => {}
                None => out.push(m),
            }
        }
    }
    out.sort_by(|a, b| a.dir.cmp(&b.dir));
    out
}

/// Total and free bytes of the drive a path lies on.
pub fn space(path: &Path) -> Option<(u64, u64)> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: zeros are a valid value of this struct of numbers
    let mut v: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: the text ends with 0, the struct lives through the call
    if unsafe { libc::statvfs(path.as_ptr(), &mut v) } != 0 {
        return None;
    }
    let free = v.f_bavail.saturating_mul(v.f_frsize);
    // what is kept for the administrator counts neither as used nor as free, as in `df`
    Some((v.f_blocks.saturating_sub(v.f_bfree).saturating_mul(v.f_frsize).saturating_add(free), free))
}

/// Size of a file and when it was written, in seconds since 1970. `None` for a folder or link, and when nobody can say.
pub fn size_and_time(path: &Path) -> Option<(u64, u32)> {
    let about = path.symlink_metadata().ok().filter(|m| m.is_file())?;
    Some((about.len(), about.mtime().clamp(0, u32::MAX.into()) as u32))
}

/// Year, month and day where this computer stands, from seconds since 1970.
pub fn local_date(seconds: u32) -> (i32, u32, u32) {
    // SAFETY: zeros are a valid value of this struct of numbers, it and the time live through the call
    let here = unsafe {
        let mut here: libc::tm = std::mem::zeroed();
        libc::localtime_r(&seconds.into(), &mut here);
        here
    };
    (here.tm_year + 1900, here.tm_mon as u32 + 1, here.tm_mday as u32)
}

/// Whether the drive a path lies on has a head that must move: there, much parallel reading only makes it slower.
pub fn spinning(path: &Path) -> bool {
    let Ok(dev) = path.metadata().map(|m| m.dev()) else { return false };
    let at = format!("/sys/dev/block/{}:{}", libc::major(dev), libc::minor(dev));
    // a partition has no queue of its own, but the drive above it
    ["queue", "../queue"].iter().any(|q| std::fs::read(format!("{at}/{q}/rotational")).is_ok_and(|b| b == b"1\n"))
}

/// The name a person gave the file system on a device.
fn label(source: &str) -> Option<String> {
    let device = std::fs::canonicalize(source).ok()?;
    let mut all = std::fs::read_dir("/dev/disk/by-label").ok()?.flatten();
    let hit = all.find(|e| std::fs::canonicalize(e.path()).is_ok_and(|d| d == device))?;
    // blanks are written as `\x20`
    Some(hit.file_name().to_string_lossy().replace("\\x20", " "))
}

fn drive(m: Mount) -> Option<Drive> {
    let (total, free) = space(&m.dir)?;
    let local = !m.is_network();
    let top = m.dir == Path::new("/");
    let label = label(&m.source).unwrap_or_else(|| if top { "System".into() } else { String::new() });
    (total > 0).then_some(Drive { path: m.dir, label, system: m.system, total, free, local })
}

/// The drives at this computer.
pub fn near_drives() -> Vec<Drive> {
    near(for_people(mounts().unwrap_or_default()), &ROOTS)
}

fn near(all: Vec<Mount>, roots: &Mutex<BTreeSet<PathBuf>>) -> Vec<Drive> {
    let there: Vec<PathBuf> = all.iter().map(|m| m.dir.clone()).collect();
    let questions = all.into_iter().filter(|m| !m.is_network()).map(|m| || drive(m)).collect();
    let mut found: Vec<_> = scan::answers(questions, Duration::from_secs(3)).collect();
    found.sort_by_key(|f| f.0);
    let found: Vec<Drive> = found.into_iter().map(|f| f.1).collect();
    let mut roots = roots.lock().unwrap_or_else(PoisonError::into_inner);
    // those on the network stay known for as long as they are mounted
    roots.retain(|r| there.contains(r));
    roots.extend(found.iter().map(|d| d.path.clone()));
    found
}

/// The drives on the network by their paths, each with the question about it, which can take forever.
pub fn far_drives() -> Vec<(PathBuf, impl FnOnce() -> Option<Drive> + Send + 'static)> {
    let far = for_people(mounts().unwrap_or_default()).into_iter().filter(Mount::is_network);
    let ask = |m: Mount| {
        let d = drive(m)?;
        ROOTS.lock().unwrap_or_else(PoisonError::into_inner).insert(d.path.clone());
        Some(d)
    };
    far.map(|m| (m.dir.clone(), move || ask(m))).collect()
}

/// Whether the path is that of a whole drive. Those besides `/` are known once `drives` has listed them.
pub fn is_drive(path: &Path) -> bool {
    path == Path::new("/") || ROOTS.lock().unwrap_or_else(PoisonError::into_inner).contains(path)
}

/// Here a name may hold any sign, so a path means what it says.
pub fn plain(path: &str) -> PathBuf {
    path.into()
}

/// A path as a person or another program gives it, the way the rest wants it: whole and without links, so that what must
/// not be deleted is recognized.
pub fn tidy(path: &str) -> PathBuf {
    tidy_path(Path::new(path))
}

/// The same for a name that need not be text.
pub fn tidy_path(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.into())
}

/// Linux has no limit that must be got around, as Windows does.
pub fn long_path(path: &Path) -> PathBuf {
    path.into()
}

pub fn is_admin() -> bool {
    // SAFETY: takes nothing and only returns a number
    unsafe { libc::geteuid() == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_drive_is_there() {
        let all = near_drives();
        // what is read goes by the path that `tidy` makes, and by that a drive must still be found among these
        assert!(all.iter().all(|d| tidy(d.path.to_str().unwrap()) == d.path));
        let root = all.iter().find(|d| d.path == Path::new("/")).unwrap();
        assert!(root.total >= root.free && !root.system.is_empty());
        assert!(is_drive(Path::new("/")) && !is_drive(Path::new("/usr")));
    }

    #[test]
    fn a_drive_is_known_before_the_network_answers() {
        let mount = |dir: &str, system: &str| Mount { dir: dir.into(), source: "x".into(), system: system.into() };
        // one on the network that has answered before, and one that is no longer mounted
        let roots = Mutex::new(["/tmp", "/weg"].map(PathBuf::from).into());
        let found = near(vec![mount("/usr", "ext4"), mount("/tmp", "nfs4")], &roots);
        assert_eq!(found.iter().map(|d| &*d.path).collect::<Vec<_>>(), [Path::new("/usr")]);
        assert_eq!(roots.into_inner().unwrap(), ["/tmp", "/usr"].map(PathBuf::from).into());
    }

    #[test]
    fn drives_for_people() {
        let m = |dir: &str, source: &str, system: &str| Mount {
            dir: dir.into(),
            source: source.into(),
            system: system.into(),
        };
        let all = vec![
            m("/", "/dev/sda2", "btrfs"),
            m("/home", "/dev/sda2", "btrfs"),
            m("/proc", "proc", "proc"),
            m("/boot/efi", "/dev/sda1", "vfat"),
            m("/snap/core/1", "/dev/loop0", "squashfs"),
            m("/run/media/ich/Alte Fotos", "/dev/sdb1", "ext4"),
            m("/mnt/nas", "nas:/daten", "nfs4"),
            m("/mnt/ceph", "mon:/", "ceph"),
            m("/run/user/1000", "tmpfs", "tmpfs"),
        ];
        let found: Vec<_> = for_people(all).into_iter().map(|m| m.dir).collect();
        assert_eq!(found, ["/", "/mnt/ceph", "/mnt/nas", "/run/media/ich/Alte Fotos"].map(PathBuf::from));
    }

    #[test]
    fn subvolumes_belong_to_the_drive() {
        let m = |dir: &str, source: &str, system: &str| Mount {
            dir: dir.into(),
            source: source.into(),
            system: system.into(),
        };
        let all = || {
            vec![
                m("/", "/dev/sda2", "btrfs"),
                m("/home/x", "/dev/sda2", "btrfs"),
                m("/home", "/dev/sda2", "btrfs"),
                m("/.snapshots", "/dev/sda2", "btrfs"),
                m("/daten", "/dev/sdb1", "ext4"),
            ]
        };
        assert_eq!(same_drive(all(), Path::new("/")), ["/home", "/home/x"].map(PathBuf::from));
        assert_eq!(same_drive(all(), Path::new("/home")), ["/home/x"].map(PathBuf::from));
        assert!(same_drive(all(), Path::new("/daten/x")).is_empty());
    }
}
