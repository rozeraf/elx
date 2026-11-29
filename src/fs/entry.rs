use std::fs::{FileType, Metadata};
use std::path::PathBuf;

use crate::git::GitStatus;

#[derive(Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub abs_path: PathBuf,
    /// `None` when `lstat` failed (a directory readable but not searchable): listed like `ls` does,
    /// with `?` for everything unknown.
    pub metadata: Option<Metadata>,
    /// From the metadata, or from `readdir` when the metadata could not be read.
    pub file_type: Option<FileType>,
    /// Lossy (`\u{fffd}` for bytes that are not UTF-8), for sorting and icon lookups.
    pub name: String,
    /// The name as on disk; what is displayed, with invalid bytes escaped.
    pub raw_name: std::ffi::OsString,
    pub link_target: Option<PathBuf>,
    /// Symlink whose target is a directory; grouped with directories like `ls --group-directories-first`.
    pub links_to_dir: bool,
    /// Symlink whose target does not exist (or cannot be reached).
    pub broken_link: bool,
    pub children: Option<Vec<Entry>>,
    pub git_status: Option<GitStatus>,
    /// Directory matched a collapse pattern: its children were not read, only counted.
    pub collapsed: Option<usize>,
    /// `--total-size`: what a directory holds, from `fs::size::fill`.
    pub total_size: Option<u64>,
}

/// Absolute, with `..` resolved through the file system: the parent is canonicalized and the last
/// component kept, so a symlink itself is not followed. Used for hyperlinks, which should name the
/// real directory for `elx ../x`.
pub fn link_path(path: &std::path::Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    if !absolute
        .components()
        .any(|c| c == std::path::Component::ParentDir)
    {
        return absolute;
    }
    match (absolute.parent(), absolute.file_name()) {
        (Some(parent), Some(name)) => parent
            .canonicalize()
            .map(|parent| parent.join(name))
            .unwrap_or(absolute),
        // Ends in `..`: a directory, so resolving it whole follows no symlink of interest.
        _ => absolute.canonicalize().unwrap_or(absolute),
    }
}

impl Entry {
    /// The size shown, sorted and filtered by: a directory's total with `--total-size`.
    pub fn size(&self) -> u64 {
        self.total_size
            .unwrap_or_else(|| self.metadata.as_ref().map_or(0, Metadata::len))
    }

    pub fn modified(&self) -> Option<std::time::SystemTime> {
        self.metadata.as_ref().and_then(|m| m.modified().ok())
    }

    pub fn created(&self) -> Option<std::time::SystemTime> {
        self.metadata.as_ref().and_then(|m| m.created().ok())
    }

    /// A real directory (a symlink to one is not).
    pub fn is_dir(&self) -> bool {
        self.file_type.is_some_and(|t| t.is_dir())
    }

    pub fn is_symlink(&self) -> bool {
        self.file_type.is_some_and(|t| t.is_symlink())
    }

    /// Permission bits and file type; `None` when the metadata could not be read.
    pub fn mode(&self) -> Option<u32> {
        use std::os::unix::fs::MetadataExt;
        self.metadata.as_ref().map(MetadataExt::mode)
    }

    /// An entry `readdir` returned but `lstat` could not read: only its name and, when the file
    /// system reports it, its type are known.
    pub fn unreadable(path: PathBuf, abs_path: PathBuf, file_type: Option<FileType>) -> Self {
        let raw_name = path.file_name().unwrap_or(path.as_os_str()).to_os_string();
        Self {
            name: raw_name.to_string_lossy().into_owned(),
            raw_name,
            path,
            abs_path,
            metadata: None,
            file_type,
            link_target: None,
            links_to_dir: false,
            broken_link: false,
            children: None,
            git_status: None,
            collapsed: None,
            total_size: None,
        }
    }

    pub fn from_path(path: PathBuf) -> std::io::Result<Self> {
        // Keep symlinks as hyperlink targets instead of resolving them to their destination.
        let abs_path = link_path(&path);
        Self::with_abs_path(path, abs_path)
    }

    /// The walker knows the absolute path already; `std::path::absolute` costs a `getcwd`.
    pub fn with_abs_path(path: PathBuf, abs_path: PathBuf) -> std::io::Result<Self> {
        let metadata = std::fs::symlink_metadata(&path)?;
        let raw_name = path.file_name().unwrap_or(path.as_os_str()).to_os_string();
        let name = raw_name.to_string_lossy().into_owned();

        let link_target = if metadata.file_type().is_symlink() {
            std::fs::read_link(&path).ok()
        } else {
            None
        };

        let target = link_target.as_ref().map(|_| std::fs::metadata(&path));
        let links_to_dir = target
            .as_ref()
            .is_some_and(|t| t.as_ref().is_ok_and(|m| m.is_dir()));
        let broken_link = target.is_some_and(|t| t.is_err());

        Ok(Self {
            links_to_dir,
            broken_link,
            path,
            abs_path,
            file_type: Some(metadata.file_type()),
            metadata: Some(metadata),
            name,
            raw_name,
            link_target,
            children: None,
            git_status: None,
            collapsed: None,
            total_size: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::link_path;

    #[test]
    fn parent_components_are_resolved_but_the_last_symlink_is_kept() {
        let root = std::env::temp_dir().join(format!("elx-link-path-{}", std::process::id()));
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::os::unix::fs::symlink("a", root.join("link")).unwrap();
        let real = root.canonicalize().unwrap();
        assert_eq!(link_path(&root.join("a/b/../b")), real.join("a/b"));
        assert_eq!(link_path(&root.join("a/b/..")), real.join("a"));
        assert_eq!(
            link_path(&root.join("a/../link")),
            real.join("link"),
            "the symlink stays"
        );
        assert_eq!(
            link_path(&root.join("a")),
            root.join("a"),
            "no .. : left as given"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
