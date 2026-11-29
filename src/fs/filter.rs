use crate::fs::entry::Entry;
use crate::git::GitStatus;
use ignore::gitignore::Gitignore;
use std::fs::Metadata;
use std::time::SystemTime;

/// Filters applied after the walk. A directory with loaded children is kept when it matches itself
/// or still has children left after filtering, so the tree keeps the path to every match.
pub struct EntryFilter {
    pub changed: bool,
    /// Matched against files only, or against directories with `dirs_only`.
    pub only: Option<Gitignore>,
    pub dirs_only: bool,
    pub files_only: bool,
    /// Size and time bounds, matched like `only`: against files, or directories with `dirs_only`.
    pub larger: Option<u64>,
    pub smaller: Option<u64>,
    pub newer: Option<SystemTime>,
    pub older: Option<SystemTime>,
}

impl EntryFilter {
    fn is_active(&self) -> bool {
        self.changed
            || self.only.is_some()
            || self.dirs_only
            || self.files_only
            || self.has_bounds()
    }

    fn has_bounds(&self) -> bool {
        self.larger.is_some()
            || self.smaller.is_some()
            || self.newer.is_some()
            || self.older.is_some()
    }

    fn within_bounds(&self, metadata: &Metadata) -> bool {
        let size = metadata.len();
        let modified = metadata.modified().ok();
        self.larger.is_none_or(|n| size > n)
            && self.smaller.is_none_or(|n| size < n)
            && self.newer.is_none_or(|t| modified.is_some_and(|m| m >= t))
            && self.older.is_none_or(|t| modified.is_some_and(|m| m < t))
    }

    fn matches(&self, entry: &Entry) -> bool {
        let is_dir = entry.metadata.is_dir();
        let type_ok = if self.dirs_only {
            is_dir
        } else if self.files_only {
            !is_dir
        } else {
            true
        };
        let only_ok = self.only.as_ref().is_none_or(|only| {
            (!is_dir || self.dirs_only) && only.matched(&entry.path, is_dir).is_ignore()
        });
        let changed_ok = !self.changed
            || matches!(
                entry.git_status,
                Some(
                    GitStatus::Conflict
                        | GitStatus::Modified
                        | GitStatus::Added
                        | GitStatus::Deleted
                        | GitStatus::Untracked
                )
            );
        let bounds_ok = !self.has_bounds()
            || ((!is_dir || self.dirs_only) && self.within_bounds(&entry.metadata));
        type_ok && only_ok && changed_ok && bounds_ok
    }

    pub fn apply(&self, entries: Vec<Entry>) -> Vec<Entry> {
        if !self.is_active() {
            return entries;
        }
        entries
            .into_iter()
            .filter_map(|mut entry| match entry.children.take() {
                Some(children) => {
                    let kept = self.apply(children);
                    let keep = self.matches(&entry) || !kept.is_empty();
                    entry.children = Some(kept);
                    keep.then_some(entry)
                }
                None => self.matches(&entry).then_some(entry),
            })
            .collect()
    }
}
