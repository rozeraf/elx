use crate::config::GitIgnoreMode;
use crate::fs::entry::Entry;
use crate::git::{GitStatus, find_repo, get_statuses, status_for_path};
use anyhow::Result;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use ignore::{WalkBuilder, WalkState};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock, mpsc};

pub struct WalkOptions {
    pub show_hidden: bool,
    pub git_ignore: GitIgnoreMode,
    /// Honor `.ignore` and `.elxignore` files.
    pub ignore_files: bool,
    pub max_depth: usize,
    pub ignore_globs: Vec<String>,
    /// The part of `ignore_globs` given on the command line, only used to explain hidden entries.
    pub cli_ignore_globs: Vec<String>,
    pub collapse_globs: Vec<String>,
    /// Count entries the walk skipped (costs one extra `read_dir` per directory).
    pub count_hidden: bool,
    /// Keep the filesystem order (`--sort none`); the parallel walk does not preserve it.
    pub fs_order: bool,
    /// Open repositories and compute git status (`DisplayOptions::git_status`).
    pub git_status: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct HiddenCounts {
    pub dotfiles: usize,
    /// Reported as ignored by `git status`.
    pub gitignored: usize,
    /// Config or `[all]`/`[tree]` patterns.
    pub pattern: usize,
    /// `--ignore` on the command line.
    pub cli_pattern: usize,
    /// `.elxignore`/`.ignore` files.
    pub ignore_files: usize,
    /// Hidden by more than one of the above (not `--ignore`): no single flag but `-u` shows them.
    pub several: usize,
}

impl HiddenCounts {
    pub fn add(&mut self, other: &HiddenCounts) {
        self.dotfiles += other.dotfiles;
        self.gitignored += other.gitignored;
        self.pattern += other.pattern;
        self.cli_pattern += other.cli_pattern;
        self.ignore_files += other.ignore_files;
        self.several += other.several;
    }

    pub fn total(&self) -> usize {
        self.dotfiles
            + self.gitignored
            + self.pattern
            + self.cli_pattern
            + self.ignore_files
            + self.several
    }
}

#[derive(Debug, Default)]
pub struct WalkStats {
    pub hidden: HiddenCounts,
    /// Entries or directories that could not be read; already reported on stderr.
    pub errors: usize,
}

pub struct Walker {
    path: PathBuf,
    opts: WalkOptions,
}

type Statuses = Arc<HashMap<PathBuf, GitStatus>>;

/// Shared by all walker threads.
struct Shared {
    root: PathBuf,
    /// Not resolving symlinks: hyperlinks point at the path as listed.
    abs_root: PathBuf,
    /// Resolved: git status is keyed by canonical paths.
    canon_root: PathBuf,
    root_statuses: Statuses,
    /// The listed path is inside an ignored directory.
    root_ignored: bool,
    /// Nested repositories met during the walk, by canonical root.
    nested: RwLock<HashMap<PathBuf, Statuses>>,
    ignore: Arc<Gitignore>,
    cli_ignore: Gitignore,
    collapse: Gitignore,
    hide_git_ignored: bool,
    /// `.ignore`/`.elxignore` files are honoured (not `-u`).
    ignore_files: bool,
    git_status: bool,
    show_hidden: bool,
    max_depth: usize,
}

/// Git context of one directory, computed once per directory (and thread) instead of per entry.
#[derive(Clone)]
struct DirCtx {
    canon: PathBuf,
    statuses: Statuses,
    /// The directory is ignored or inside an ignored directory.
    ignored: bool,
}

/// What a walker thread found. Nearly every message is an `Entry`, so boxing it would only add
/// an allocation per entry.
#[allow(clippy::large_enum_variant)]
enum Found {
    Entry {
        parent: PathBuf,
        entry: Entry,
        descended: bool,
    },
    Error,
}

/// Like ls: `cannot open directory 'x': Permission denied`, without repeating the path or the
/// errno that `ignore` and `std::io` add.
pub(crate) fn describe_walk_error(err: &ignore::Error) -> String {
    match err {
        ignore::Error::WithDepth { err, .. } => describe_walk_error(err),
        ignore::Error::WithPath { path, err } => {
            let what = if path.is_dir() {
                "cannot open directory"
            } else {
                "cannot access"
            };
            let reason = match err.as_ref() {
                ignore::Error::Io(io) => io_message(io),
                other => describe_walk_error(other),
            };
            format!(
                "{what} '{}': {reason}",
                crate::display::formatter::escape_terminal_os(path.as_os_str())
            )
        }
        // `ignore` gives no path for an error while iterating a directory, only for opening it.
        ignore::Error::Io(io) => format!("cannot read a directory entry: {}", io_message(io)),
        other => other.to_string(),
    }
}

pub fn io_message(err: &std::io::Error) -> String {
    let text = err.to_string();
    match text.find(" (os error") {
        Some(end) => text[..end].to_string(),
        None => text,
    }
}

/// Gitignore semantics: patterns are relative to `root`, later lines win, `!pattern` re-includes.
pub fn build_matcher(root: &Path, globs: &[String]) -> Result<Gitignore> {
    let mut builder = GitignoreBuilder::new(root);
    for glob in globs {
        builder.add_line(None, glob)?;
    }
    Ok(builder.build()?)
}

impl Shared {
    fn rel<'a>(&self, path: &'a Path) -> &'a Path {
        path.strip_prefix(&self.root).unwrap_or(path)
    }

    fn dir_ctx(&self, dir: &Path, cache: &mut HashMap<PathBuf, DirCtx>) -> DirCtx {
        if let Some(ctx) = cache.get(dir) {
            return ctx.clone();
        }
        let ctx = match dir.parent().filter(|_| dir != self.root) {
            None => DirCtx {
                canon: self.canon_root.clone(),
                statuses: self.root_statuses.clone(),
                ignored: self.root_ignored,
            },
            Some(parent) => {
                let parent = self.dir_ctx(parent, cache);
                let canon = self.canon_root.join(self.rel(dir));
                // The walk does not follow symlinks, so canonical root + relative path is canonical.
                let own = parent.statuses.get(&canon).copied();
                let nested = self.nested.read().ok().and_then(|n| n.get(&canon).cloned());
                match nested {
                    // Inside a nested repository only its own status counts, even when the
                    // outer repository ignores the whole directory.
                    Some(statuses) => DirCtx {
                        ignored: false,
                        statuses,
                        canon,
                    },
                    None => DirCtx {
                        ignored: parent.ignored || own == Some(GitStatus::Ignored),
                        statuses: parent.statuses,
                        canon,
                    },
                }
            }
        };
        cache.insert(dir.to_path_buf(), ctx.clone());
        ctx
    }

    fn status(ctx: &DirCtx, name: &std::ffi::OsStr) -> Option<GitStatus> {
        ctx.statuses
            .get(&ctx.canon.join(name))
            .copied()
            .or(ctx.ignored.then_some(GitStatus::Ignored))
    }

    /// One walker callback; runs on many threads at once.
    fn visit(
        &self,
        result: Result<ignore::DirEntry, ignore::Error>,
        cache: &mut HashMap<PathBuf, DirCtx>,
        tx: &mpsc::Sender<Found>,
    ) -> WalkState {
        let dirent = match result {
            Ok(dirent) => dirent,
            Err(err) => {
                // Like ls: report unreadable entries and keep listing the rest.
                eprintln!("elx: {}", describe_walk_error(&err));
                let _ = tx.send(Found::Error);
                return WalkState::Continue;
            }
        };
        let depth = dirent.depth();
        if depth == 0 {
            return WalkState::Continue;
        }
        // From readdir, so it is known even when lstat below fails.
        let readdir_type = dirent.file_type();
        let path = dirent.into_path();
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return WalkState::Continue;
        };
        let parent = parent.to_path_buf();
        let abs_path = self.abs_root.join(self.rel(&path));
        let mut entry = match Entry::with_abs_path(path.clone(), abs_path.clone()) {
            Ok(entry) => entry,
            Err(err) => {
                // Like ls: report it, then list it with what is known (`d????????? ... name`).
                eprintln!(
                    "elx: cannot access '{}': {}",
                    crate::display::formatter::escape_terminal_os(path.as_os_str()),
                    io_message(&err)
                );
                let _ = tx.send(Found::Error);
                let git_status = Self::status(&self.dir_ctx(&parent, cache), name);
                let mut entry = Entry::unreadable(path.clone(), abs_path, readdir_type);
                entry.git_status = git_status;
                let _ = tx.send(Found::Entry {
                    parent,
                    entry,
                    descended: false,
                });
                return WalkState::Skip;
            }
        };
        let ctx = self.dir_ctx(&parent, cache);
        entry.git_status = Self::status(&ctx, name);
        if self.hide_git_ignored && entry.git_status == Some(GitStatus::Ignored) {
            return WalkState::Skip;
        }

        let mut descended = false;
        if entry.is_dir() && depth < self.max_depth {
            if self.collapse.matched(&path, true).is_ignore() {
                entry.collapsed = Some(std::fs::read_dir(&path).map_or(0, |dir| dir.count()));
            } else {
                descended = true;
                // A nested repository (or submodule) has its own .gitignore and status, which the
                // outer repository's git status does not look into. Registered before its
                // children are read, which happens only after this callback returns. The
                // `.git` check is one stat per directory; only real repositories pay for discovery.
                if self.git_status
                    && path.join(".git").exists()
                    && let Some(repo) = find_repo(&entry.abs_path)
                {
                    let canon = ctx.canon.join(name);
                    let statuses = get_statuses(&repo, true, std::slice::from_ref(&entry.abs_path));
                    if let Ok(mut nested) = self.nested.write() {
                        nested.insert(canon, Arc::new(statuses));
                    }
                }
            }
        }
        let _ = tx.send(Found::Entry {
            parent,
            entry,
            descended,
        });
        if descended {
            WalkState::Continue
        } else {
            WalkState::Skip
        }
    }

    /// Whether `.ignore`/`.elxignore` files hide `path` (canonical, as the `ignore` crate reads
    /// the parents of a canonicalized root). Like the crate: the nearest match in each kind of
    /// file, parents of the root included, then `.elxignore`'s answer if it has one, else `.ignore`'s.
    fn hidden_by_ignore_files(path: &Path, is_dir: bool, matchers: &mut IgnoreFileCache) -> bool {
        let mut answers: [Option<bool>; 2] = [None, None];
        for dir in path.ancestors().skip(1) {
            if !matchers.contains_key(dir) {
                let files = [".elxignore", ".ignore"].map(|name| ignore_file(dir, name));
                matchers.insert(dir.to_path_buf(), files);
            }
            let Some(files) = matchers.get(dir) else {
                break;
            };
            for (answer, file) in answers.iter_mut().zip(files.iter()) {
                if answer.is_none() {
                    *answer = match file.as_ref().map(|m| m.matched(path, is_dir)) {
                        Some(ignore::Match::Ignore(_)) => Some(true),
                        Some(ignore::Match::Whitelist(_)) => Some(false),
                        _ => None,
                    };
                }
            }
            if answers[0].is_some() {
                break;
            }
        }
        answers[0].or(answers[1]).unwrap_or(false)
    }

    fn count_hidden(
        &self,
        dir: &Path,
        shown: &HashSet<OsString>,
        cache: &mut HashMap<PathBuf, DirCtx>,
        matchers: &mut IgnoreFileCache,
    ) -> HiddenCounts {
        let mut hidden = HiddenCounts::default();
        let Ok(read) = std::fs::read_dir(dir) else {
            return hidden;
        };
        let ctx = self.dir_ctx(dir, cache);
        for dirent in read.flatten() {
            let name = dirent.file_name();
            // Shown entries, unreadable ones included (reported as errors), are not "hidden".
            if shown.contains(&name) {
                continue;
            }
            let entry_path = dirent.path();
            let is_dir = dirent.file_type().is_ok_and(|t| t.is_dir());
            // Every reason, not the first: the footer's flag hint must be one that shows the entry.
            if self.cli_ignore.matched(&entry_path, is_dir).is_ignore() {
                // No flag undoes an explicit --ignore, whatever else applies.
                hidden.cli_pattern += 1;
                continue;
            }
            let canon = self.canon_root.join(self.rel(&entry_path));
            let reasons = [
                !self.show_hidden && name.as_encoded_bytes().starts_with(b"."),
                self.hide_git_ignored && Self::status(&ctx, &name) == Some(GitStatus::Ignored),
                self.ignore.matched(&entry_path, is_dir).is_ignore(),
                self.ignore_files && Self::hidden_by_ignore_files(&canon, is_dir, matchers),
            ];
            let counters = [
                &mut hidden.dotfiles,
                &mut hidden.gitignored,
                &mut hidden.pattern,
                &mut hidden.ignore_files,
            ];
            match reasons.iter().filter(|r| **r).count() {
                // Not hidden by anything elx knows of (created during the walk, say): not counted.
                0 => {}
                1 => {
                    for (reason, counter) in reasons.iter().zip(counters) {
                        if *reason {
                            *counter += 1;
                        }
                    }
                }
                _ => hidden.several += 1,
            }
        }
        hidden
    }
}

impl Walker {
    pub fn new(path: &Path, opts: WalkOptions) -> Self {
        Self {
            path: path.to_path_buf(),
            opts,
        }
    }

    pub fn collect(&self) -> Result<(Vec<Entry>, WalkStats)> {
        let canon_root = self.path.canonicalize().unwrap_or(self.path.clone());
        // Gitignore is decided by git status rather than by the walker's own .gitignore matching,
        // so tracked files that match a pattern stay visible, as in git.
        let root_statuses = match find_repo(&canon_root).filter(|_| self.opts.git_status) {
            Some(repo) => get_statuses(&repo, true, std::slice::from_ref(&canon_root)),
            None => HashMap::new(),
        };
        // Listing inside an ignored directory (elx target) shows its contents.
        let root_ignored = status_for_path(&root_statuses, &canon_root) == Some(GitStatus::Ignored);
        let shared = Arc::new(Shared {
            root: self.path.clone(),
            abs_root: crate::fs::entry::link_path(&self.path),
            canon_root,
            root_statuses: Arc::new(root_statuses),
            root_ignored,
            nested: RwLock::new(HashMap::new()),
            ignore: Arc::new(build_matcher(&self.path, &self.opts.ignore_globs)?),
            cli_ignore: build_matcher(&self.path, &self.opts.cli_ignore_globs)?,
            collapse: build_matcher(&self.path, &self.opts.collapse_globs)?,
            hide_git_ignored: self.opts.git_ignore == GitIgnoreMode::Hide && !root_ignored,
            git_status: self.opts.git_status,
            ignore_files: self.opts.ignore_files,
            show_hidden: self.opts.show_hidden,
            max_depth: self.opts.max_depth,
        });

        let ignore = shared.ignore.clone();
        let mut builder = WalkBuilder::new(&self.path);
        builder
            .hidden(!self.opts.show_hidden)
            .git_ignore(false)
            .git_exclude(false)
            .git_global(false)
            .ignore(self.opts.ignore_files)
            .max_depth(Some(self.opts.max_depth))
            .filter_entry(move |e| {
                let is_dir = e.file_type().is_some_and(|t| t.is_dir());
                !ignore.matched(e.path(), is_dir).is_ignore()
            });
        if self.opts.ignore_files {
            builder.add_custom_ignore_filename(".elxignore");
        }

        // Several threads walk at once (much faster on large trees, cold cache or not); the tree
        // is rebuilt from the unordered results below and sorted later anyway.
        let (tx, rx) = mpsc::channel();
        builder.build_parallel().run(|| {
            let shared = shared.clone();
            let tx = tx.clone();
            let mut cache = HashMap::new();
            Box::new(move |result| shared.visit(result, &mut cache, &tx))
        });
        drop(tx);

        let mut stats = WalkStats::default();
        let mut children: HashMap<PathBuf, Vec<Entry>> = HashMap::new();
        let mut descended: HashSet<PathBuf> = HashSet::from([self.path.clone()]);
        for found in rx {
            match found {
                Found::Entry {
                    parent,
                    entry,
                    descended: down,
                } => {
                    if down {
                        descended.insert(entry.path.clone());
                    }
                    children.entry(parent).or_default().push(entry);
                }
                Found::Error => stats.errors += 1,
            }
        }

        if self.opts.count_hidden {
            stats.hidden = count_all_hidden(&shared, &descended, &children);
        }
        if self.opts.fs_order {
            restore_fs_order(&mut children);
        }
        let entries = attach(&self.path, &mut children, &descended);
        Ok((entries, stats))
    }
}

/// Re-reads each directory once: `read_dir` gives the same order every time on an unchanged
/// directory, which is the order `ls -U` shows.
fn restore_fs_order(children: &mut HashMap<PathBuf, Vec<Entry>>) {
    for (dir, list) in children.iter_mut() {
        let Ok(read) = std::fs::read_dir(dir) else {
            continue;
        };
        let position: HashMap<OsString, usize> = read
            .flatten()
            .enumerate()
            .map(|(i, dirent)| (dirent.file_name(), i))
            .collect();
        list.sort_by_key(|e| {
            e.path
                .file_name()
                .and_then(|name| position.get(name).copied())
                .unwrap_or(usize::MAX)
        });
    }
}

fn attach(
    dir: &Path,
    children: &mut HashMap<PathBuf, Vec<Entry>>,
    descended: &HashSet<PathBuf>,
) -> Vec<Entry> {
    let mut list = children.remove(dir).unwrap_or_default();
    for entry in &mut list {
        if descended.contains(&entry.path) {
            entry.children = Some(attach(&entry.path, children, descended));
        }
    }
    list
}

/// Per directory: its `.elxignore` and `.ignore` rules, if it has them.
type IgnoreFileCache = HashMap<PathBuf, [Option<Gitignore>; 2]>;

fn ignore_file(dir: &Path, name: &str) -> Option<Gitignore> {
    let file = dir.join(name);
    if !file.is_file() {
        return None;
    }
    let mut builder = GitignoreBuilder::new(dir);
    builder.add(file);
    builder.build().ok()
}

/// One `read_dir` per walked directory, spread over a few threads like the walk itself.
fn count_all_hidden(
    shared: &Shared,
    descended: &HashSet<PathBuf>,
    children: &HashMap<PathBuf, Vec<Entry>>,
) -> HiddenCounts {
    let dirs: Vec<&PathBuf> = descended.iter().collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = dirs.len().div_ceil(threads).max(1);
    let mut total = HiddenCounts::default();
    std::thread::scope(|scope| {
        let workers: Vec<_> = dirs
            .chunks(chunk)
            .map(|dirs| {
                scope.spawn(move || {
                    let mut cache = HashMap::new();
                    let mut matchers = HashMap::new();
                    let mut counts = HiddenCounts::default();
                    for dir in dirs {
                        let shown: HashSet<OsString> = children
                            .get(*dir)
                            .into_iter()
                            .flatten()
                            .filter_map(|e| e.path.file_name().map(OsString::from))
                            .collect();
                        counts.add(&shared.count_hidden(dir, &shown, &mut cache, &mut matchers));
                    }
                    counts
                })
            })
            .collect();
        for worker in workers {
            if let Ok(counts) = worker.join() {
                total.add(&counts);
            }
        }
    });
    total
}

#[cfg(test)]
mod tests {
    use super::{HiddenCounts, WalkOptions, Walker};

    #[test]
    fn walk_errors_say_what_failed() {
        let bare = ignore::Error::WithDepth {
            depth: 3,
            err: Box::new(ignore::Error::Io(std::io::Error::from_raw_os_error(5))),
        };
        assert_eq!(
            super::describe_walk_error(&bare),
            "cannot read a directory entry: Input/output error"
        );
        let with_path = ignore::Error::WithPath {
            path: "/nonexistent/x".into(),
            err: Box::new(ignore::Error::Io(std::io::Error::from_raw_os_error(13))),
        };
        assert_eq!(
            super::describe_walk_error(&with_path),
            "cannot access '/nonexistent/x': Permission denied"
        );
    }
    use crate::config::GitIgnoreMode;
    use std::process::Command;

    fn walk(root: &std::path::Path, git_ignore: GitIgnoreMode, show_hidden: bool) -> HiddenCounts {
        let walker = Walker::new(
            root,
            WalkOptions {
                show_hidden,
                git_ignore,
                ignore_files: true,
                max_depth: usize::MAX,
                ignore_globs: vec!["*.log".into(), "*.tmp".into()],
                cli_ignore_globs: vec!["*.tmp".into()],
                collapse_globs: vec!["collapsed".into()],
                count_hidden: true,
                fs_order: false,
                git_status: true,
            },
        );
        walker.collect().unwrap().1.hidden
    }

    #[test]
    fn counts_hidden_entries_by_reason_across_the_tree() {
        let root = std::env::temp_dir().join(format!("elx-walker-test-{}", std::process::id()));
        for (file, content) in [
            (".gitignore", "built\n*.tmp\nboth\n"),
            (".elxignore", "secret\nboth\n"),
            ("built", ""),
            ("both", ""),
            ("a.log", ""),
            ("secret", ""),
            ("visible", ""),
            ("x.tmp", ""),
            ("sub/.hidden", ""),
            ("sub/b.log", ""),
            ("collapsed/.x", ""),
            ("collapsed/c.log", ""),
        ] {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            // GIT_DIR from a hook would point git at another repository.
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .status()
            .unwrap();
        assert!(status.success());

        let hide = walk(&root, GitIgnoreMode::Hide, false);
        let dim = walk(&root, GitIgnoreMode::Dim, false);
        let all = walk(&root, GitIgnoreMode::Hide, true);
        std::fs::remove_dir_all(&root).unwrap();

        // Dotfiles: .git, .gitignore, .elxignore, sub/.hidden. Collapsed dirs are not read.
        assert_eq!(
            hide,
            HiddenCounts {
                dotfiles: 4,
                // built; x.tmp is gitignored too, but --ignore hides it whatever -G does.
                gitignored: 1,
                pattern: 2,
                cli_pattern: 1,
                ignore_files: 1,
                // both: .gitignore and .elxignore; -G alone would not show it.
                several: 1,
            }
        );
        assert_eq!(dim.gitignored, 0);
        assert_eq!(dim.cli_pattern, 1);
        assert_eq!(
            dim.ignore_files, 2,
            "without gitignore hiding, both has one reason left"
        );
        assert_eq!(all.dotfiles, 0);
        assert_eq!(all.gitignored, 1);
    }

    #[test]
    fn ignore_file_reasons_follow_the_walk_rules() {
        let root = std::env::temp_dir().join(format!("elx-walker-ignore-{}", std::process::id()));
        for (file, content) in [
            // A parent's .elxignore beats a nearer .ignore negation, as in the ignore crate.
            ("t1/.elxignore", "foo\n"),
            ("t1/c/.ignore", "!foo\n"),
            ("t1/c/foo", ""),
            ("t1/c/vis", ""),
            // A symlinked root: the parents of its target hold the rules, not the link's.
            ("t2/realparent/.ignore", "bar\n"),
            ("t2/realparent/real/bar", ""),
            ("t2/realparent/real/vis", ""),
            ("t2/other/.ignore", "vis\n"),
        ] {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        std::os::unix::fs::symlink("../realparent/real", root.join("t2/other/link")).unwrap();

        let t1 = walk(&root.join("t1/c"), GitIgnoreMode::Show, true);
        let t2 = walk(&root.join("t2/other/link"), GitIgnoreMode::Show, true);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(t1.ignore_files, 1, "{t1:?}");
        assert_eq!(t2.ignore_files, 1, "{t2:?}");
        assert_eq!(t2.total(), 1, "{t2:?}");
    }
}
