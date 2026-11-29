mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new(files: &[&str], config: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "elx-filter-test-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(root.join("files")).unwrap();
        for file in files {
            let path = root.join("files").join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        std::fs::create_dir_all(root.join("config/elx")).unwrap();
        std::fs::write(root.join("config/elx/config.toml"), config).unwrap();
        Self(root)
    }

    fn write(&self, name: &str, content: &str) {
        std::fs::write(self.0.join("files").join(name), content).unwrap();
    }

    fn run(&self, args: &[&str]) -> std::process::Output {
        common::elx()
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .args(["--no-icons", "--no-color", "--no-hyperlinks"])
            .args(args)
            .arg(self.0.join("files"))
            .output()
            .unwrap()
    }

    fn list(&self, args: &[&str]) -> Vec<String> {
        self.list_at("", args)
    }

    fn list_at(&self, sub: &str, args: &[&str]) -> Vec<String> {
        let mut command = common::elx();
        let output = command
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .args(["-T", "--no-icons", "--no-color", "--no-hyperlinks"])
            .args(args)
            .arg(self.0.join("files").join(sub))
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output.stderr);
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .map(|line| {
                line.trim_start_matches(|c: char| " │├└─".contains(c))
                    .to_string()
            })
            .collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn has(list: &[String], name: &str) -> bool {
    list.iter().any(|line| line == name)
}

#[test]
fn cli_negation_reincludes_config_pattern() {
    let fixture = Fixture::new(
        &[".env", ".env.example", "a.log"],
        "ignore = [\".env*\", \"*.log\"]\n",
    );
    let list = fixture.list(&["-a"]);
    assert!(
        !has(&list, ".env") && !has(&list, ".env.example") && !has(&list, "a.log"),
        "{list:?}"
    );
    let list = fixture.list(&["-a", "--ignore", "!.env.example"]);
    assert!(
        has(&list, ".env.example") && !has(&list, ".env") && !has(&list, "a.log"),
        "{list:?}"
    );
}

#[test]
fn patterns_with_a_slash_are_anchored_to_the_listed_root() {
    let fixture = Fixture::new(&["sub/keep.txt", "other/sub/keep.txt"], "");
    let list = fixture.list(&["--ignore", "sub/keep.txt"]);
    assert_eq!(
        list.iter().filter(|l| *l == "keep.txt").count(),
        1,
        "{list:?}"
    );
    let list = fixture.list(&["--ignore", "keep.txt"]);
    assert!(!has(&list, "keep.txt"), "{list:?}");
}

#[test]
fn listed_root_is_never_filtered_by_its_own_pattern() {
    let fixture = Fixture::new(&["target/built"], "ignore = [\"target\"]\n");
    assert!(has(&fixture.list_at("target", &[]), "built"));
    assert!(!has(&fixture.list(&[]), "target"));
}

#[test]
fn elxignore_hides_entries_unless_unrestricted() {
    let fixture = Fixture::new(&["secret", "nested/also-secret", "nested/visible"], "");
    fixture.write(".elxignore", "secret\nalso-secret\n");
    let list = fixture.list(&[]);
    assert!(
        !has(&list, "secret") && !has(&list, "also-secret") && has(&list, "visible"),
        "{list:?}"
    );
    for flag in ["-u", "-aa"] {
        let list = fixture.list(&[flag]);
        assert!(
            has(&list, "secret") && has(&list, "also-secret") && has(&list, ".elxignore"),
            "{flag}: {list:?}"
        );
    }
}

#[test]
fn unrestricted_and_no_config_ignore_drop_config_patterns() {
    let fixture = Fixture::new(&["a.log", "b.tmp", ".hidden"], "ignore = [\"*.log\"]\n");
    let list = fixture.list(&[]);
    assert!(!has(&list, "a.log") && !has(&list, ".hidden"));
    let list = fixture.list(&["--no-config-ignore", "--ignore", "*.tmp"]);
    assert!(
        has(&list, "a.log") && !has(&list, "b.tmp") && !has(&list, ".hidden"),
        "{list:?}"
    );
    let list = fixture.list(&["-u"]);
    assert!(has(&list, "a.log") && has(&list, ".hidden"), "{list:?}");
}

#[test]
fn only_keeps_matching_files_and_the_dirs_leading_to_them() {
    let fixture = Fixture::new(
        &[
            "src/main.rs",
            "src/notes.txt",
            "docs/guide.md",
            "Cargo.toml",
        ],
        "",
    );
    let list = fixture.list(&["--only", "*.rs,*.toml"]);
    assert_eq!(list, ["src", "main.rs", "Cargo.toml"]);
    let list = fixture.list_at("", &["--only", "*.rs"]);
    assert!(!has(&list, "docs") && !has(&list, "notes.txt"), "{list:?}");
}

#[test]
fn type_filters_in_tree_and_flat_views() {
    let fixture = Fixture::new(&["a/b/file", "top.txt"], "");
    for dir in ["a/c", "empty"] {
        std::fs::create_dir_all(fixture.0.join("files").join(dir)).unwrap();
    }
    let list = fixture.list(&["-D"]);
    assert_eq!(list, ["a", "b", "c", "empty"]);
    let list = fixture.list(&["--files-only"]);
    assert_eq!(list, ["a", "b", "file", "top.txt"]);
    let list = fixture.list(&["--files-only", "--depth", "1"]);
    assert_eq!(list, ["top.txt"]);
    let list = fixture.list(&["-D", "--only", "b"]);
    assert_eq!(list, ["a", "b"]);
}

#[test]
fn size_bounds_keep_files_and_the_dirs_leading_to_them() {
    let fixture = Fixture::new(&["empty.txt", "sub/small.txt"], "");
    fixture.write("big.bin", &"x".repeat(2000));
    std::fs::write(fixture.0.join("files/sub/big.bin"), "x".repeat(5000)).unwrap();
    std::fs::create_dir_all(fixture.0.join("files/nothing")).unwrap();
    assert_eq!(
        fixture.list(&["--larger", "1K"]),
        ["sub", "big.bin", "big.bin"]
    );
    assert_eq!(
        fixture.list(&["--smaller", "1"]),
        ["sub", "small.txt", "empty.txt"]
    );
    assert_eq!(
        fixture.list(&["--larger", "1K", "--smaller", "4K"]),
        ["big.bin"]
    );
    assert_eq!(fixture.run(&["--larger", "lots"]).status.code(), Some(2));
}

#[test]
fn total_size_feeds_size_bounds_and_bytes_shows_exact_sizes() {
    let fixture = Fixture::new(&["small/empty.txt"], "");
    std::fs::create_dir_all(fixture.0.join("files/big/deep")).unwrap();
    std::fs::write(fixture.0.join("files/big/deep/blob"), "x".repeat(50_000)).unwrap();
    // Above a directory's own size on any file system (4096 on ext4, less on btrfs).
    assert_eq!(
        fixture.list(&["-D", "--larger", "20K", "--total-size"]),
        ["big", "deep"]
    );
    assert!(
        fixture.list(&["-D", "--larger", "20K"]).is_empty(),
        "own size without the flag"
    );
    let output = fixture.run(&["-l", "--bytes", "--total-size", "-D"]);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout
            .lines()
            .any(|l| l.contains(" 50000 ") && l.ends_with(" big")),
        "{stdout}"
    );
    assert!(
        stdout
            .lines()
            .any(|l| l.contains(" 0 ") && l.ends_with(" small")),
        "{stdout}"
    );
}

#[test]
fn time_and_size_shorthands_break_ties_by_name_a_to_z() {
    use std::time::{Duration, SystemTime};
    let fixture = Fixture::new(&["b", "a", "c", "z"], "");
    let base = SystemTime::now() - Duration::from_secs(3600);
    for (name, age) in [("a", 0), ("b", 0), ("c", 0), ("z", 60)] {
        let file = std::fs::File::options()
            .write(true)
            .open(fixture.0.join("files").join(name))
            .unwrap();
        file.set_modified(base + Duration::from_secs(age)).unwrap();
    }
    fixture.write("big", "xxxx");
    let names = |args: &[&str]| {
        let output = fixture.run(&[&["-1"], args].concat());
        String::from_utf8(output.stdout)
            .unwrap()
            .split_whitespace()
            .filter(|n| *n != "big")
            .map(String::from)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&["-t"]),
        ["z", "a", "b", "c"],
        "newest first, ties A→Z"
    );
    assert_eq!(
        names(&["-tr"]),
        ["c", "b", "a", "z"],
        "-r reverses everything"
    );
    assert_eq!(names(&["-S"]), ["a", "b", "c", "z"], "same size, A→Z");
}

#[test]
fn time_bounds_use_the_modification_time() {
    use std::time::{Duration, SystemTime};
    let fixture = Fixture::new(&["new.txt", "old.txt", "sub/old.txt"], "");
    let ten_days_ago = SystemTime::now() - Duration::from_secs(10 * 86_400);
    for old in ["old.txt", "sub/old.txt"] {
        std::fs::File::options()
            .write(true)
            .open(fixture.0.join("files").join(old))
            .unwrap()
            .set_modified(ten_days_ago)
            .unwrap();
    }
    assert_eq!(fixture.list(&["--newer", "2d"]), ["new.txt"]);
    assert_eq!(
        fixture.list(&["--older", "1w"]),
        ["sub", "old.txt", "old.txt"]
    );
    assert_eq!(
        fixture
            .list(&["--newer", "2000-01-01", "--files-only"])
            .len(),
        4
    );
    let list = fixture.list(&["-D", "--newer", "1h"]);
    assert_eq!(list, ["sub"], "with -D the directory's own time counts");
}

#[test]
fn filter_profiles_add_only_and_ignore_patterns() {
    let fixture = Fixture::new(
        &["main.rs", "a.tmp", "b.txt", "lib/x.rs"],
        "[filter.rust]\nonly = [\"*.rs\"]\n[filter.tmp]\nignore = [\"*.tmp\"]\n",
    );
    assert_eq!(
        fixture.list(&["--filter", "rust"]),
        ["lib", "x.rs", "main.rs"]
    );
    let list = fixture.list(&["--filter", "tmp"]);
    assert!(!has(&list, "a.tmp") && has(&list, "b.txt"), "{list:?}");
    let list = fixture.list(&["-u", "--filter", "tmp"]);
    assert!(!has(&list, "a.tmp"), "kept with -u: {list:?}");
    let list = fixture.list(&["--filter", "tmp", "--ignore", "!a.tmp"]);
    assert!(has(&list, "a.tmp"), "--ignore wins: {list:?}");
    let list = fixture.list(&["--filter", "rust,tmp", "--only", "*.txt"]);
    assert_eq!(list, ["lib", "x.rs", "b.txt", "main.rs"]);
    let output = fixture.run(&["--filter", "nope"]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("unknown filter profile 'nope' (defined: rust, tmp)"),
        "{stderr}"
    );
}

#[test]
fn unreadable_directory_is_reported_and_the_rest_is_listed() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new(&["locked/inner", "open/file"], "");
    let locked = fixture.0.join("files/locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let output = fixture.run(&["-T"]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    if std::fs::read_dir(&locked).is_ok() && unsafe { libc::geteuid() } == 0 {
        return; // root can read anything; nothing to test
    }
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{stdout}{stderr}");
    assert!(stderr.contains("cannot open directory '"), "{stderr}");
    assert!(
        stderr.trim_end().ends_with("': Permission denied"),
        "{stderr}"
    );
    assert!(
        stdout.contains("locked") && stdout.contains("file"),
        "{stdout}"
    );
}

#[test]
fn entries_of_a_directory_without_search_permission_are_listed_with_question_marks() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new(&["noexec/a.txt", "noexec/sub/x"], "");
    let dir = fixture.0.join("files/noexec");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o644)).unwrap();
    let output = common::elx()
        .env("XDG_CONFIG_HOME", fixture.0.join("config"))
        .args(["-l", "--no-icons", "--no-color", "--no-git"])
        .arg(&dir)
        .output()
        .unwrap();
    let root = std::fs::symlink_metadata(dir.join("a.txt")).is_ok();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    if root {
        return; // root can stat anything; nothing to test
    }
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{stdout}{stderr}");
    assert!(
        stderr.contains("cannot access") && stderr.contains("a.txt"),
        "{stderr}"
    );
    let words = |name: &str| -> Vec<String> {
        stdout
            .lines()
            .find(|l| l.ends_with(name))
            .unwrap_or_default()
            .split_whitespace()
            .map(String::from)
            .collect()
    };
    // Like ls: the type from readdir, then ? for everything that needs stat.
    assert_eq!(
        words(" a.txt"),
        ["-?????????", "?", "?", "?", "?", "?", "a.txt"],
        "{stdout}"
    );
    assert_eq!(
        words(" sub").first().map(String::as_str),
        Some("d?????????"),
        "{stdout}"
    );

    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o644)).unwrap();
    let output = common::elx()
        .env("XDG_CONFIG_HOME", fixture.0.join("config"))
        .args(["-l", "--total-size", "--no-icons", "--no-color", "--no-git"])
        .arg(&dir)
        .output()
        .unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(stderr.matches("sub'").count(), 1, "reported once: {stderr}");
}
