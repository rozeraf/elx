use crate::fs::entry::Entry;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// `--total-size`: sets `total_size` on every directory entry, nested children included, like
/// `du --apparent-size -x`: the sizes of everything below it (links not followed, hidden and
/// ignored entries counted, mount points not entered), the directories' own sizes not.
/// One walk over the subtrees of the top-level directories, then a bottom-up sum. Unreadable
/// parts are not counted.
pub fn fill(entries: &mut [Entry]) {
    let mut roots: Vec<PathBuf> = entries
        .iter()
        .filter(|e| e.metadata.is_dir())
        .map(|e| e.path.clone())
        .collect();
    roots.sort();
    roots.dedup();
    // A root inside another one (`elx -d a a/b`) is measured by the outer walk already.
    let nested: HashSet<PathBuf> = roots
        .iter()
        .filter(|r| roots.iter().any(|o| o != *r && r.starts_with(o)))
        .cloned()
        .collect();
    roots.retain(|r| !nested.contains(r));
    if roots.is_empty() {
        return;
    }
    let totals = measure(&roots);
    assign(entries, &totals);
}

fn assign(entries: &mut [Entry], totals: &HashMap<PathBuf, u64>) {
    for entry in entries {
        if entry.metadata.is_dir() {
            entry.total_size = Some(totals.get(&entry.path).copied().unwrap_or(0));
        }
        if let Some(children) = &mut entry.children {
            assign(children, totals);
        }
    }
}

enum Found {
    Dir(PathBuf),
    File {
        parent: PathBuf,
        size: u64,
    },
    /// A file with several hard links: counted once, under its smallest path, so the result
    /// does not depend on which thread saw it first.
    Linked {
        inode: (u64, u64),
        path: PathBuf,
        size: u64,
    },
}

fn measure(roots: &[PathBuf]) -> HashMap<PathBuf, u64> {
    use ignore::{WalkBuilder, WalkState};
    use std::os::unix::fs::MetadataExt;
    let mut builder = WalkBuilder::new(&roots[0]);
    for root in &roots[1..] {
        builder.add(root);
    }
    builder.standard_filters(false).follow_links(false);
    let mounts = mount_points();
    let (tx, rx) = std::sync::mpsc::channel();
    builder.build_parallel().run(|| {
        let tx = tx.clone();
        let mounts = &mounts;
        Box::new(move |dirent| {
            let Ok(dirent) = dirent else {
                return WalkState::Continue;
            };
            let found = if dirent.file_type().is_some_and(|t| t.is_dir()) {
                if dirent.depth() > 0 && is_mount_point(dirent.path(), mounts.as_ref()) {
                    return WalkState::Skip;
                }
                Found::Dir(dirent.into_path())
            } else {
                let Ok(metadata) = dirent.metadata() else {
                    return WalkState::Continue;
                };
                let size = metadata.len();
                if metadata.nlink() > 1 {
                    Found::Linked {
                        inode: (metadata.dev(), metadata.ino()),
                        path: dirent.into_path(),
                        size,
                    }
                } else {
                    let Some(parent) = dirent.path().parent() else {
                        return WalkState::Continue;
                    };
                    Found::File {
                        parent: parent.to_path_buf(),
                        size,
                    }
                }
            };
            let _ = tx.send(found);
            WalkState::Continue
        })
    });
    drop(tx);

    let mut totals: HashMap<PathBuf, u64> = HashMap::new();
    let mut dirs = Vec::new();
    let mut linked: HashMap<(u64, u64), (PathBuf, u64)> = HashMap::new();
    for found in rx {
        match found {
            Found::Dir(path) => dirs.push(path),
            Found::File { parent, size } => *totals.entry(parent).or_default() += size,
            Found::Linked { inode, path, size } => {
                let slot = linked.entry(inode).or_insert_with(|| (path.clone(), size));
                if path < slot.0 {
                    slot.0 = path;
                }
            }
        }
    }
    for (path, size) in linked.into_values() {
        if let Some(parent) = path.parent() {
            *totals.entry(parent.to_path_buf()).or_default() += size;
        }
    }
    // Deepest first, so every directory has its children's totals before it is added to its parent.
    dirs.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    for dir in &dirs {
        if roots.iter().any(|root| root == dir) {
            continue;
        }
        let total = totals.get(dir).copied().unwrap_or(0);
        if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
            *totals.entry(Path::to_path_buf(parent)).or_default() += total;
        }
    }
    totals
}

/// Mount points from `/proc/self/mountinfo`; `None` when it cannot be read (no `/proc`).
fn mount_points() -> Option<HashSet<PathBuf>> {
    let text = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    Some(parse_mountinfo(&text))
}

/// The fifth field of each line, with the kernel's octal escapes (`\040` for a space) undone.
fn parse_mountinfo(text: &str) -> HashSet<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    text.lines()
        .filter_map(|line| line.split(' ').nth(4))
        .map(|field| {
            let bytes = field.as_bytes();
            let mut out = Vec::with_capacity(bytes.len());
            let mut i = 0;
            while i < bytes.len() {
                let octal = bytes
                    .get(i + 1..i + 4)
                    .filter(|d| bytes[i] == b'\\' && d.iter().all(|b| (b'0'..=b'7').contains(b)));
                match octal {
                    Some(d) => {
                        out.push((d[0] - b'0') * 64 + (d[1] - b'0') * 8 + (d[2] - b'0'));
                        i += 4;
                    }
                    None => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            PathBuf::from(std::ffi::OsString::from_vec(out))
        })
        .collect()
}

/// A directory on another device than its parent is a boundary only if something is mounted
/// there. On ext4 and most file systems that is every device change; btrfs gives each
/// subvolume its own device, and a subvolume that is just a directory (`btrfs subvolume create`,
/// container storage, snapshots kept in the tree) is walked like one. Without a mount table,
/// every device change is a boundary, as with `du -x`.
fn is_mount_point(dir: &Path, mounts: Option<&HashSet<PathBuf>>) -> bool {
    use std::os::unix::fs::MetadataExt;
    let device = |path: &Path| std::fs::symlink_metadata(path).map(|m| m.dev());
    let parent = dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    match (device(dir), device(parent)) {
        (Ok(own), Ok(up)) if own == up => false,
        (Ok(_), Ok(_)) => match mounts {
            Some(mounts) => std::fs::canonicalize(dir).is_ok_and(|real| mounts.contains(&real)),
            None => true,
        },
        // Unreadable: the walk reports nothing for it either way.
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::fill;

    #[test]
    fn mountinfo_fields_are_unescaped() {
        let text = "27 32 0:25 / /proc rw - proc proc rw\n\
                    90 32 0:48 / /mnt/my\\040disk rw - ext4 /dev/sdb1 rw\n\
                    91 32 0:49 /@home /home rw - btrfs /dev/nvme0n1p2 rw\n";
        let mounts = super::parse_mountinfo(text);
        for path in ["/proc", "/mnt/my disk", "/home"] {
            assert!(
                mounts.contains(std::path::Path::new(path)),
                "{path}: {mounts:?}"
            );
        }
        assert_eq!(mounts.len(), 3);
    }

    #[test]
    fn a_directory_on_the_same_device_is_never_a_boundary() {
        let dir = std::env::temp_dir().join(format!("elx-mount-test-{}/sub", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!super::is_mount_point(&dir, None));
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
        let proc_mounts = super::mount_points();
        if proc_mounts
            .as_ref()
            .is_some_and(|m| m.contains(std::path::Path::new("/proc")))
        {
            assert!(super::is_mount_point(
                std::path::Path::new("/proc"),
                proc_mounts.as_ref()
            ));
        }
    }
    use crate::fs::entry::Entry;

    #[test]
    fn totals_sum_the_whole_subtree_once() {
        let root = std::env::temp_dir().join(format!("elx-total-size-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a/b/.hidden")).unwrap();
        std::fs::create_dir_all(root.join("empty")).unwrap();
        std::fs::write(root.join("a/one"), "x".repeat(100)).unwrap();
        std::fs::write(root.join("a/b/two"), "x".repeat(20)).unwrap();
        std::fs::write(root.join("a/b/.hidden/three"), "x".repeat(3)).unwrap();
        std::fs::hard_link(root.join("a/one"), root.join("a/b/one-again")).unwrap();
        std::os::unix::fs::symlink("one", root.join("a/link")).unwrap();

        let mut a = Entry::from_path(root.join("a")).unwrap();
        let mut b = Entry::from_path(root.join("a/b")).unwrap();
        b.children = Some(vec![Entry::from_path(root.join("a/b/two")).unwrap()]);
        a.children = Some(vec![b]);
        let mut entries = vec![
            a,
            Entry::from_path(root.join("empty")).unwrap(),
            Entry::from_path(root.join("a/one")).unwrap(),
        ];
        fill(&mut entries);
        // one (100, hard link counted once) + link (3) + two (20) + three (3).
        assert_eq!(entries[0].total_size, Some(126));
        let b = &entries[0].children.as_ref().unwrap()[0];
        // Paths compare by component: a/b/one-again < a/one, so the linked file belongs to a/b.
        assert_eq!(b.total_size, Some(123));
        assert_eq!(entries[1].total_size, Some(0));
        assert_eq!(entries[2].total_size, None, "files keep their own size");
        assert_eq!(entries[2].size(), 100);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
