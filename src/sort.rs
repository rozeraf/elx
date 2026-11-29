use crate::config::{GroupDirs, SortConfig, SortKey};
use crate::fs::entry::Entry;

#[derive(Debug, Clone)]
pub struct SortOptions {
    pub by: SortKey,
    /// `-t`/`-S`: the primary key sorts newest/largest first. Unlike `reverse`, ties on it still
    /// go A→Z, as in ls.
    pub by_descending: bool,
    pub secondary_by: Option<SortKey>,
    pub ignore_case: bool,
    pub reverse: bool,
    pub group_dirs: GroupDirs,
    pub dotfiles_first: bool,
}

impl From<&SortConfig> for SortOptions {
    fn from(c: &SortConfig) -> Self {
        Self {
            by: c.by,
            by_descending: false,
            secondary_by: c.secondary_by,
            ignore_case: c.ignore_case,
            reverse: c.reverse,
            group_dirs: c.group_dirs,
            dotfiles_first: c.dotfiles_first,
        }
    }
}

/// Digit runs compare as numbers (`v2 < v10`). Case folding is done by the caller.
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    let mut a_chars = a.chars().peekable();
    let mut b_chars = b.chars().peekable();

    loop {
        match (a_chars.peek().copied(), b_chars.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(ac), Some(bc)) => {
                if ac.is_ascii_digit() && bc.is_ascii_digit() {
                    let an = collect_digits(&mut a_chars);
                    let bn = collect_digits(&mut b_chars);
                    match an.cmp(&bn) {
                        Ordering::Equal => continue,
                        other => return other,
                    }
                } else {
                    a_chars.next();
                    b_chars.next();
                    match ac.cmp(&bc) {
                        Ordering::Equal => continue,
                        other => return other,
                    }
                }
            }
        }
    }
}

fn collect_digits<I: Iterator<Item = char>>(iter: &mut std::iter::Peekable<I>) -> u64 {
    let mut n = 0u64;
    while let Some(&c) = iter.peek() {
        if c.is_ascii_digit() {
            n = n.saturating_mul(10).saturating_add(c as u64 - '0' as u64);
            iter.next();
        } else {
            break;
        }
    }
    n
}

fn git_priority(status: &Option<crate::git::GitStatus>) -> u8 {
    use crate::git::GitStatus;
    match status {
        Some(GitStatus::Conflict) => 0,
        Some(GitStatus::Modified) => 1,
        Some(GitStatus::Added) => 2,
        Some(GitStatus::Deleted) => 3,
        Some(GitStatus::Untracked) => 4,
        Some(GitStatus::Ignored) => 5,
        None => 6,
    }
}

/// Per-entry sort keys, computed once instead of in every one of the O(n log n) comparisons.
struct Keys {
    /// Lowercased name with `ignore_case`, otherwise unused.
    folded_name: Option<String>,
    extension: String,
}

impl Keys {
    fn new(entry: &Entry, opts: &SortOptions) -> Self {
        let uses = |key: SortKey| opts.by == key || opts.secondary_by == Some(key);
        let by_name = uses(SortKey::Name) || uses(SortKey::NameNatural) || uses(SortKey::Extension);
        let fold = |s: &str| {
            if opts.ignore_case {
                s.to_lowercase()
            } else {
                s.to_string()
            }
        };
        Self {
            folded_name: (by_name && opts.ignore_case).then(|| entry.name.to_lowercase()),
            extension: if uses(SortKey::Extension) {
                entry
                    .path
                    .extension()
                    .map(|x| fold(&x.to_string_lossy()))
                    .unwrap_or_default()
            } else {
                String::new()
            },
        }
    }

    fn name<'a>(&'a self, entry: &'a Entry) -> &'a str {
        self.folded_name.as_deref().unwrap_or(&entry.name)
    }
}

/// Single key only; `compare_entries` applies grouping and reverse.
fn cmp_by_key(a: &Entry, ka: &Keys, b: &Entry, kb: &Keys, key: SortKey) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    match key {
        SortKey::None => Ordering::Equal,
        SortKey::Name => ka.name(a).cmp(kb.name(b)),
        SortKey::NameNatural => natural_cmp(ka.name(a), kb.name(b)),
        SortKey::Extension => ka
            .extension
            .cmp(&kb.extension)
            .then_with(|| ka.name(a).cmp(kb.name(b))),
        SortKey::Size => a.size().cmp(&b.size()),
        SortKey::Modified => a.metadata.modified().ok().cmp(&b.metadata.modified().ok()),
        SortKey::Created => a.metadata.created().ok().cmp(&b.metadata.created().ok()),
        SortKey::GitStatus => git_priority(&a.git_status).cmp(&git_priority(&b.git_status)),
    }
}

fn is_dotfile(entry: &Entry) -> bool {
    entry.name.starts_with('.')
}

fn compare_entries(
    a: &Entry,
    ka: &Keys,
    b: &Entry,
    kb: &Keys,
    opts: &SortOptions,
) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    // Grouping (dirs, dotfiles) is never affected by reverse.
    if opts.group_dirs != GroupDirs::Mixed {
        let a_dir = a.metadata.is_dir() || a.links_to_dir;
        let b_dir = b.metadata.is_dir() || b.links_to_dir;
        if a_dir != b_dir {
            let dirs_first = if a_dir {
                Ordering::Less
            } else {
                Ordering::Greater
            };
            return if opts.group_dirs == GroupDirs::First {
                dirs_first
            } else {
                dirs_first.reverse()
            };
        }
    }

    if opts.dotfiles_first {
        let a_dot = is_dotfile(a);
        let b_dot = is_dotfile(b);
        if a_dot != b_dot {
            return if a_dot {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
    }

    let flip = |o: Ordering| if opts.reverse { o.reverse() } else { o };
    let mut primary = cmp_by_key(a, ka, b, kb, opts.by);
    if opts.by_descending {
        primary = primary.reverse();
    }
    let primary = flip(primary);
    if primary != Ordering::Equal {
        return primary;
    }
    let secondary = opts
        .secondary_by
        .map_or(Ordering::Equal, |key| flip(cmp_by_key(a, ka, b, kb, key)));
    if secondary != Ordering::Equal || opts.by == SortKey::None {
        return secondary;
    }
    // Like ls, equal keys (same size, same mtime, names equal but for case) fall back to the
    // exact name, so the order does not depend on the order the parallel walk found entries in.
    flip(
        a.name
            .cmp(&b.name)
            .then_with(|| a.raw_name.cmp(&b.raw_name)),
    )
}

pub fn sort_entries(entries: &mut Vec<Entry>, opts: &SortOptions) {
    if matches!(opts.by, SortKey::None)
        && opts.group_dirs == GroupDirs::Mixed
        && !opts.dotfiles_first
    {
        return;
    }

    let mut keyed: Vec<(Keys, Entry)> = std::mem::take(entries)
        .into_iter()
        .map(|entry| (Keys::new(&entry, opts), entry))
        .collect();
    keyed.sort_by(|(ka, a), (kb, b)| compare_entries(a, ka, b, kb, opts));
    *entries = keyed.into_iter().map(|(_, entry)| entry).collect();

    for entry in entries.iter_mut() {
        if let Some(children) = &mut entry.children {
            sort_entries(children, opts);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SortOptions, sort_entries};
    use crate::config::SortConfig;
    use crate::fs::entry::Entry;

    fn sorted(names: &[&str], by: crate::config::SortKey, ignore_case: bool) -> Vec<String> {
        let root = std::env::temp_dir().join(format!(
            "elx-sort-keys-{}-{by:?}-{ignore_case}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut entries: Vec<Entry> = names
            .iter()
            .map(|name| {
                std::fs::write(root.join(name), "").unwrap();
                Entry::from_path(root.join(name)).unwrap()
            })
            .collect();
        let config = SortConfig {
            by,
            ignore_case,
            ..SortConfig::default()
        };
        sort_entries(&mut entries, &SortOptions::from(&config));
        std::fs::remove_dir_all(&root).unwrap();
        entries.into_iter().map(|e| e.name).collect()
    }

    #[test]
    fn cached_keys_keep_case_and_natural_order() {
        use crate::config::SortKey;
        assert_eq!(
            sorted(&["b10", "B2", "a"], SortKey::NameNatural, true),
            ["a", "B2", "b10"]
        );
        assert_eq!(
            sorted(&["b10", "B2", "a"], SortKey::NameNatural, false),
            ["B2", "a", "b10"]
        );
        assert_eq!(
            sorted(&["Zed", "alpha"], SortKey::Name, true),
            ["alpha", "Zed"]
        );
        assert_eq!(
            sorted(&["x.RS", "y.md", "z.rs", "noext"], SortKey::Extension, true),
            ["noext", "y.md", "x.RS", "z.rs"]
        );
        // Equal keys fall back to the exact name, whatever order the entries came in.
        assert_eq!(
            sorted(&["readme", "README", "Readme"], SortKey::Name, true),
            ["README", "Readme", "readme"]
        );
        assert_eq!(
            sorted(&["b", "c", "a"], SortKey::Size, false),
            ["a", "b", "c"]
        );
    }

    #[test]
    fn symlinks_to_directories_group_with_directories() {
        let root = std::env::temp_dir().join(format!("elx-sort-test-{}", std::process::id()));
        std::fs::create_dir_all(root.join("zdir")).unwrap();
        std::fs::write(root.join("afile"), "").unwrap();
        std::os::unix::fs::symlink("zdir", root.join("blink")).unwrap();
        std::os::unix::fs::symlink("afile", root.join("cfilelink")).unwrap();
        let mut entries: Vec<Entry> = ["afile", "blink", "cfilelink", "zdir"]
            .iter()
            .map(|name| Entry::from_path(root.join(name)).unwrap())
            .collect();
        sort_entries(&mut entries, &SortOptions::from(&SortConfig::default()));
        std::fs::remove_dir_all(&root).unwrap();
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["blink", "zdir", "afile", "cfilelink"]);
    }
}
