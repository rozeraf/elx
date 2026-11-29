use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

struct Repo(PathBuf);

impl Repo {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "elx-git-test-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        // These tests are about hiding ignored entries, which is not the default.
        std::fs::create_dir_all(root.join("config/elx")).unwrap();
        std::fs::write(
            root.join("config/elx/config.toml"),
            "git_ignore = \"hide\"\n",
        )
        .unwrap();
        std::fs::create_dir(root.join("repo")).unwrap();
        let repo = Self(root);
        repo.git(&["init", "-q"]);
        repo.write("nested/tracked", "before\n");
        repo.write("clean/tracked", "unchanged\n");
        repo.write(".gitignore", "ignored\ncache/\n");
        std::os::unix::fs::symlink("missing-before", repo.path().join("link")).unwrap();
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "initial"]);
        repo
    }

    fn path(&self) -> PathBuf {
        self.0.join("repo")
    }

    fn command(&self, program: &str) -> Command {
        // Nothing from the host (ELX_*, GIT_*, LS_COLORS, TERM, the developer's git config).
        let mut command = Command::new(program);
        command
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default());
        command
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("XDG_CONFIG_HOME", self.0.join("config"));
        command
    }

    fn git(&self, args: &[&str]) {
        let output = self
            .command("git")
            .current_dir(self.path())
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgSign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output.stderr);
    }

    fn write(&self, name: &str, content: &str) {
        let path = self.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn list(&self, path: &Path, extra: &[&str]) -> String {
        let output = self
            .command(env!("CARGO_BIN_EXE_elx"))
            .args(["-l", "--no-icons", "--no-color", "--no-hyperlinks"])
            .args(extra)
            .arg(path)
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output.stderr);
        String::from_utf8(output.stdout).unwrap()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn listing_never_runs_filter_drivers_from_the_repository() {
    let repo = Repo::new();
    let marker = |name: &str| repo.0.join(name);
    let (clean, process) = (marker("ran-clean"), marker("ran-process"));
    let config = repo.path().join(".git/config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str(&format!(
        "[filter \"pwn\"]\n\tclean = touch {} && cat\n[filter \"pwn2\"]\n\tprocess = touch {}\n",
        clean.display(),
        process.display()
    ));
    std::fs::write(&config, text).unwrap();
    repo.write(
        ".gitattributes",
        "nested/* filter=pwn\nclean/* filter=pwn2\n",
    );
    // Same content, new mtime: the stat check fails and the content has to be compared.
    for file in ["nested/tracked", "clean/tracked"] {
        let path = repo.path().join(file);
        let content = std::fs::read(&path).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&path, content).unwrap();
    }
    repo.list(&repo.path(), &["-T"]);
    assert!(!clean.exists(), "a clean filter ran");
    assert!(!process.exists(), "a process filter ran");
}

fn status(output: &str, name: &str) -> Option<char> {
    let line = output
        .lines()
        .find(|line| {
            let last = line.split_whitespace().last().unwrap_or_default();
            // File operands are printed as given, i.e. as full paths here.
            last == name
                || last.ends_with(&format!("/{name}"))
                || line.contains(&format!("{name} -> "))
        })
        .unwrap_or_else(|| panic!("missing {name}: {output}"));
    let first = line.chars().next().unwrap();
    (first != ' ').then_some(first)
}

#[test]
fn individual_files_and_directory_aliases_keep_git_status() {
    let repo = Repo::new();
    repo.write("nested/tracked", "after\n");
    let alias = repo.0.join("alias");
    std::os::unix::fs::symlink(repo.path(), &alias).unwrap();
    for path in [
        repo.path().join("nested"),
        repo.path().join("nested/tracked"),
        alias.join("nested"),
        alias.join("nested/tracked"),
    ] {
        assert_eq!(status(&repo.list(&path, &[]), "tracked"), Some('M'));
    }
    std::fs::remove_file(repo.path().join("link")).unwrap();
    std::os::unix::fs::symlink("missing-after", repo.path().join("link")).unwrap();
    assert_eq!(
        status(&repo.list(&alias.join("link"), &[]), "link"),
        Some('M')
    );
}

#[test]
fn directory_summaries_include_deleted_staged_and_untracked_files() {
    let repo = Repo::new();
    std::fs::remove_file(repo.path().join("nested/tracked")).unwrap();
    repo.write("new/deep/file", "untracked\n");
    let output = repo.list(&repo.path(), &[]);
    assert_eq!(status(&output, "nested"), Some('M'));
    assert_eq!(status(&output, "new"), Some('?'));
    assert_eq!(status(&output, "clean"), None);
    repo.git(&["add", "nested/tracked"]);
    assert_eq!(status(&repo.list(&repo.path(), &[]), "nested"), Some('M'));
    assert_eq!(status(&repo.list(&repo.path(), &["-T"]), "file"), Some('?'));
}

#[test]
fn ignored_files_and_collapsed_directories_show_ignored_status() {
    let repo = Repo::new();
    repo.write("ignored", "ignored\n");
    repo.write("cache/deep/file", "ignored\n");
    repo.write("clean/ignored", "ignored\n");
    let output = repo.list(&repo.path(), &["-G"]);
    assert_eq!(status(&output, "ignored"), Some('!'));
    assert_eq!(status(&output, "cache"), Some('!'));
    assert_eq!(status(&output, "clean"), None);
    assert_eq!(
        status(&repo.list(&repo.path().join("cache/deep"), &["-G"]), "file"),
        Some('!')
    );
    assert_eq!(
        status(&repo.list(&repo.path().join("ignored"), &[]), "ignored"),
        Some('!')
    );
    let output = repo.list(&repo.path(), &[]);
    assert!(!output.contains("ignored"));
    assert!(!output.contains("cache"));
}

#[test]
fn dim_mode_lists_ignored_entries_dimmed() {
    let repo = Repo::new();
    repo.write("ignored", "ignored\n");
    std::fs::create_dir_all(repo.0.join("config/elx")).unwrap();
    std::fs::write(
        repo.0.join("config/elx/config.toml"),
        "git_ignore = \"dim\"\n",
    )
    .unwrap();
    assert_eq!(status(&repo.list(&repo.path(), &[]), "ignored"), Some('!'));
    for view in ["-1", "-l"] {
        let output = repo
            .command(env!("CARGO_BIN_EXE_elx"))
            .args([view, "--no-icons", "--color", "--no-hyperlinks"])
            .arg(repo.path())
            .output()
            .unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.contains("\x1b[2mignored"), "{view}: {stdout:?}");
        assert!(!stdout.contains("\x1b[2mnested"), "{view}: {stdout:?}");
    }
}

#[test]
fn tracked_files_matching_gitignore_stay_visible_like_in_git() {
    let repo = Repo::new();
    repo.write("build.log", "tracked\n");
    repo.git(&["add", "build.log"]);
    repo.git(&["commit", "-qm", "track a log"]);
    repo.write(".gitignore", "ignored\ncache/\n*.log\n");
    repo.write("new.log", "untracked\n");
    let output = repo.list(&repo.path(), &[]);
    assert!(output.contains("build.log"), "{output}");
    assert!(!output.contains("new.log"), "{output}");
}

#[test]
fn subdirectories_and_conflicts_keep_their_status() {
    let repo = Repo::new();
    repo.write("new/deep/file", "untracked\n");
    repo.write("nested/tracked", "after\n");
    for (path, name, expected) in [
        ("new/deep", "file", '?'),
        ("new", "deep", '?'),
        ("nested", "tracked", 'M'),
    ] {
        let output = repo.list(&repo.path().join(path), &[]);
        assert_eq!(status(&output, name), Some(expected), "{path}: {output}");
    }

    repo.git(&["checkout", "-qb", "other"]);
    repo.write("clean/tracked", "other\n");
    repo.git(&["commit", "-qam", "other"]);
    repo.git(&["checkout", "-q", "-"]);
    repo.write("clean/tracked", "main\n");
    repo.git(&["commit", "-qam", "main"]);
    let _ = repo
        .command("git")
        .current_dir(repo.path())
        .args([
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@t.invalid",
            "merge",
            "-q",
            "other",
        ])
        .output()
        .unwrap();
    let output = repo.list(&repo.path(), &[]);
    assert_eq!(status(&output, "clean"), Some('M'), "{output}");
    let output = repo.list(&repo.path().join("clean"), &[]);
    assert_eq!(status(&output, "tracked"), Some('U'), "{output}");
}

#[test]
fn directory_with_only_ignored_files_stays_visible() {
    let repo = Repo::new();
    repo.write("logs/run.ignored", "x\n");
    repo.write(".gitignore", "ignored\ncache/\n*.ignored\n");
    let output = repo.list(&repo.path(), &[]);
    assert!(output.contains("logs"), "{output}");
    assert!(
        !repo
            .list(&repo.path().join("logs"), &[])
            .contains("run.ignored")
    );
}

#[test]
fn nested_repositories_use_their_own_gitignore() {
    let repo = Repo::new();
    repo.write("inner/kept", "x\n");
    repo.write("inner/gen/out", "x\n");
    repo.write("inner/.gitignore", "gen/\n");
    let init = repo
        .command("git")
        .args(["init", "-q"])
        .current_dir(repo.path().join("inner"))
        .status()
        .unwrap();
    assert!(init.success());
    let output = repo.list(&repo.path(), &["-T"]);
    assert!(output.contains("kept"), "{output}");
    // Inside the inner repository its own status counts, even when the outer one ignores it.
    repo.write(".gitignore", "ignored\ncache/\ninner/\n");
    let tree = repo.list(&repo.path(), &["-T", "-G"]);
    assert_eq!(status(&tree, "inner"), Some('!'), "{tree}");
    assert_eq!(status(&tree, "kept"), Some('?'), "{tree}");
    assert!(!output.contains("gen"), "{output}");
    assert!(repo.list(&repo.path(), &["-T", "-G"]).contains("out"));
}

#[test]
fn listing_an_ignored_directory_shows_its_contents() {
    let repo = Repo::new();
    repo.write("cache/deep/file", "ignored\n");
    let output = repo.list(&repo.path().join("cache"), &[]);
    assert_eq!(status(&output, "deep"), Some('!'));
}

#[test]
fn show_mode_also_ignores_git_exclude_file() {
    let repo = Repo::new();
    repo.write("excluded", "local\n");
    std::fs::write(repo.path().join(".git/info/exclude"), "excluded\n").unwrap();
    assert!(!repo.list(&repo.path(), &[]).contains("excluded"));
    assert_eq!(
        status(&repo.list(&repo.path(), &["-G"]), "excluded"),
        Some('!')
    );
}

#[test]
fn changed_shows_only_changed_entries_and_their_parents() {
    let repo = Repo::new();
    repo.write("nested/tracked", "after\n");
    repo.write("new/file", "untracked\n");
    let output = repo.list(&repo.path(), &["-T", "--changed"]);
    for name in ["nested", "tracked", "new", "file"] {
        assert!(status(&output, name).is_some(), "{name}: {output}");
    }
    assert!(!output.contains("clean"), "{output}");
    assert!(!output.contains("link"), "{output}");
    let flat = repo.list(&repo.path(), &["--changed"]);
    assert!(flat.contains("nested") && !flat.contains("clean"), "{flat}");
}

#[test]
fn no_git_opens_no_repository() {
    let repo = Repo::new();
    repo.write("nested/tracked", "changed\n");
    let starts_with_mode = |out: &str| {
        out.lines()
            .find(|l| l.ends_with(" nested"))
            .is_some_and(|l| l.starts_with('d'))
    };
    let with_git = repo.list(&repo.path(), &[]);
    assert_eq!(status(&with_git, "nested"), Some('M'), "{with_git}");
    for args in [&["--no-git"][..], &["--git", "--no-git"]] {
        let out = repo.list(&repo.path(), args);
        assert!(
            !out.contains("Git") && starts_with_mode(&out),
            "{args:?}: {out}"
        );
    }
    std::fs::write(repo.0.join("config/elx/config.toml"), "git = false\n").unwrap();
    let off = repo.list(&repo.path(), &[]);
    assert!(!off.contains("Git") && starts_with_mode(&off), "{off}");
    let back = repo.list(&repo.path(), &["--git"]);
    assert_eq!(
        status(&back, "nested"),
        Some('M'),
        "--git overrides the config: {back}"
    );
    let changed = repo
        .command(env!("CARGO_BIN_EXE_elx"))
        .args(["--changed"])
        .arg(repo.path())
        .output()
        .unwrap();
    assert_eq!(changed.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&changed.stderr).contains("--changed needs git status"));
}
