//! The drives of this computer.

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Fixed,
    /// Sticks, cards and everything a desktop mounted for its user.
    Removable,
    /// On another computer. Asking about it may take long.
    Network,
}

/// A drive or mount point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    pub root: PathBuf,
    pub kind: Kind,
}

/// All drives that can hold files to clean, sorted by their path. Network drives are listed without asking whether
/// the other computer answers, so this never waits for one. Left out are optical drives, empty card readers and, on
/// Linux, everything that is not a drive (`/proc`, `tmpfs`, images of programs).
///
/// `measure` and `walk` stay on one drive: with `/home` on a drive of its own, `/` does not include it.
#[cfg(windows)]
pub fn drives() -> Vec<Drive> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    use windows_sys::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode};
    use windows_sys::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOTE, DRIVE_REMOVABLE};
    // An empty card reader must not make Windows ask for a card.
    // SAFETY: only changes how errors of this thread are shown, and is put back below
    let mut before = 0;
    unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut before) };
    // SAFETY: takes nothing and returns one bit per letter
    let letters = unsafe { GetLogicalDrives() };
    let found = (0..26u8)
        .filter(|n| letters & (1 << n) != 0)
        .filter_map(|n| {
            let root = [u16::from(b'A' + n), b':'.into(), b'\\'.into(), 0];
            // SAFETY: the text ends with NUL
            let kind = match unsafe { GetDriveTypeW(root.as_ptr()) } {
                DRIVE_FIXED | DRIVE_RAMDISK => Kind::Fixed,
                DRIVE_REMOVABLE => Kind::Removable,
                DRIVE_REMOTE => Kind::Network,
                _ => return None,
            };
            let root = PathBuf::from(format!("{}:\\", char::from(b'A' + n)));
            (kind == Kind::Network || root.exists()).then_some(Drive { root, kind })
        })
        .collect();
    // SAFETY: as above
    unsafe { SetThreadErrorMode(before, std::ptr::null_mut()) };
    found
}

/// All drives that can hold files to clean, sorted by their path. Network drives are listed without asking whether
/// the other computer answers, so this never waits for one. Left out are optical drives, empty card readers and, on
/// Linux, everything that is not a drive (`/proc`, `tmpfs`, images of programs).
///
/// `measure` and `walk` stay on one drive: with `/home` on a drive of its own, `/` does not include it.
#[cfg(target_os = "linux")]
pub fn drives() -> Vec<Drive> {
    of_mounts(mounts().unwrap_or_default())
}

/// Something that is mounted, a drive or not.
#[cfg(target_os = "linux")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    pub dir: PathBuf,
    /// The device, or what stands for it.
    pub source: String,
    /// The file system.
    pub system: String,
}

#[cfg(target_os = "linux")]
impl Mount {
    /// It is on another computer. Asking about it may take long.
    pub fn is_network(&self) -> bool {
        const NETWORK: [&str; 9] = ["nfs", "nfs4", "cifs", "smb3", "ceph", "9p", "davfs", "fuse.sshfs", "fuse.rclone"];
        NETWORK.contains(&&*self.system)
    }
}

/// All that is mounted, or `None` when that cannot be found out. Of what is mounted over each other only the last is in it.
#[cfg(target_os = "linux")]
pub fn mounts() -> Option<Vec<Mount>> {
    std::fs::read("/proc/self/mountinfo").ok().map(|table| parse(&table))
}

/// Names of folders may be any bytes, not only text.
#[cfg(target_os = "linux")]
fn parse(mountinfo: &[u8]) -> Vec<Mount> {
    use std::os::unix::ffi::OsStringExt;
    let mut found: Vec<Mount> = Vec::new();
    for line in mountinfo.split(|&b| b == b'\n') {
        // id parent major:minor root folder options [more] - system source options
        let mut words = line.split(|&b| b == b' ');
        let dir = words.nth(4);
        let mut tail = words.skip_while(|w| *w != b"-").skip(1);
        let (Some(dir), Some(system), Some(source)) = (dir, tail.next(), tail.next()) else { continue };
        let dir = PathBuf::from(std::ffi::OsString::from_vec(unescape(dir)));
        found.retain(|m| m.dir != dir);
        let text = |word| String::from_utf8_lossy(&unescape(word)).into_owned();
        found.push(Mount { dir, source: text(source), system: text(system) });
    }
    found
}

#[cfg(target_os = "linux")]
fn of_mounts(mounts: Vec<Mount>) -> Vec<Drive> {
    let kind = |m: &Mount| match &*m.system {
        _ if m.is_network() => Some(Kind::Network),
        "squashfs" | "iso9660" | "udf" | "erofs" => None,
        system if !m.source.starts_with("/dev/") && system != "zfs" => None,
        _ if m.dir.starts_with("/media") || m.dir.starts_with("/run/media") => Some(Kind::Removable),
        _ => Some(Kind::Fixed),
    };
    let drives = mounts.into_iter().filter_map(|m| Some(Drive { kind: kind(&m)?, root: m.dir }));
    // Containers mount single files.
    let mut found: Vec<Drive> = drives.filter(|d| d.kind == Kind::Network || d.root.is_dir()).collect();
    // The root is there whatever it lies on.
    if found.iter().all(|d| d.root != std::path::Path::new("/")) {
        found.push(Drive { root: "/".into(), kind: Kind::Fixed });
    }
    found.sort_by(|a, b| a.root.cmp(&b.root));
    found
}

/// The table writes blanks and the like as a backslash and three octal digits.
#[cfg(target_os = "linux")]
fn unescape(text: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some((&first, more)) = rest.split_first() {
        let octal = more.get(..3).filter(|_| first == b'\\').and_then(|digits| {
            digits.iter().try_fold(0u8, |n, d| {
                matches!(d, b'0'..=b'7').then_some(())?;
                n.checked_mul(8)?.checked_add(d - b'0')
            })
        });
        plain.push(octal.unwrap_or(first));
        rest = if octal.is_some() { &more[3..] } else { more };
    }
    plain
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn mount_table() {
        let table = b"22 1 8:2 / / rw shared:1 - ext4 /dev/sda2 rw\n24 22 0:5 / /proc rw - proc proc rw\n\
            25 22 8:1 / /tm\\160 rw - vfat /dev/sda1 rw\n26 22 0:6 / /run rw - tmpfs tmpfs rw\n\
            27 22 0:50 / /mnt/my\\040nas rw - nfs4 nas:/x rw\n28 22 7:0 / /usr ro - squashfs /dev/loop3 ro\nbroken\n";
        let of = |root: &str, kind| Drive { root: root.into(), kind };
        let drives = of_mounts(parse(table));
        assert_eq!(drives, [of("/", Kind::Fixed), of("/mnt/my nas", Kind::Network), of("/tmp", Kind::Fixed)]);
        assert_eq!(unescape(b"a\\0"), b"a\\0");
        // what is mounted over another drive hides it
        let over = [&table[..], b"29 25 0:51 / /tmp rw - tmpfs tmpfs rw\n"].concat();
        assert_eq!(of_mounts(parse(&over)), [of("/", Kind::Fixed), of("/mnt/my nas", Kind::Network)]);
        assert_eq!(of_mounts(Vec::new()), [of("/", Kind::Fixed)]);
    }

    /// Whoever asks, the same drives are on the network.
    #[test]
    fn on_another_computer() {
        for system in ["nfs", "nfs4", "cifs", "smb3", "ceph", "9p", "davfs", "fuse.sshfs", "fuse.rclone"] {
            let table = format!("27 22 0:50 / /mnt/x rw - {system} far:/x rw\n");
            let mounts = parse(table.as_bytes());
            assert!(mounts[0].is_network(), "{system}");
            assert_eq!(of_mounts(mounts)[1].kind, Kind::Network, "{system}");
        }
        assert!(!parse(b"22 1 8:2 / / rw - ext4 /dev/sda2 rw")[0].is_network());
    }

    #[test]
    fn a_mount_whose_name_is_no_text() {
        use std::os::unix::ffi::OsStrExt;
        let odd = std::ffi::OsStr::from_bytes(b"/mnt/\xFF a");
        assert_eq!(parse(b"23 22 8:3 / /mnt/\xFF\\040a rw - vfat /dev/sdb1 rw\n")[0].dir, odd);
    }
}
