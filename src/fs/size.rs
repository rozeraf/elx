use crate::fs::entry::Entry;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// `--total-size`: sets `total_size` on every directory entry, nested children included, like
/// `du --apparent-size -x`: the sizes of everything below it (links not followed, hidden and
/// ignored entries counted, other file systems not entered), the directories' own sizes not.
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
    builder
        .standard_filters(false)
        .follow_links(false)
        .same_file_system(true);
    let (tx, rx) = std::sync::mpsc::channel();
    builder.build_parallel().run(|| {
        let tx = tx.clone();
        Box::new(move |dirent| {
            let Ok(dirent) = dirent else {
                return WalkState::Continue;
            };
            let found = if dirent.file_type().is_some_and(|t| t.is_dir()) {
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

#[cfg(test)]
mod tests {
    use super::fill;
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
