use std::fs::Metadata;
use std::path::PathBuf;

use crate::git::GitStatus;

#[derive(Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub abs_path: PathBuf,
    pub metadata: Metadata,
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

impl Entry {
    /// The size shown, sorted and filtered by: a directory's total with `--total-size`.
    pub fn size(&self) -> u64 {
        self.total_size.unwrap_or(self.metadata.len())
    }

    pub fn from_path(path: PathBuf) -> std::io::Result<Self> {
        // Keep symlinks as hyperlink targets instead of resolving them to their destination.
        let abs_path = std::path::absolute(&path).unwrap_or_else(|_| path.clone());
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
            metadata,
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
