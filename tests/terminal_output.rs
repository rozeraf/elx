use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "elx-terminal-test-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        std::fs::create_dir_all(path.join("config/elx")).unwrap();
        // Line counts below check that names cannot inject newlines; a header row would add one.
        std::fs::write(
            path.join("config/elx/config.toml"),
            "[long]\nheaders = false\n",
        )
        .unwrap();
        std::fs::create_dir(path.join("files")).unwrap();
        std::fs::write(path.join("files/evil\x1b[31m\nFAKE"), "").unwrap();
        std::os::unix::fs::symlink("target\x1b]2;injected\x07\nFAKE", path.join("files/link"))
            .unwrap();
        Self(path)
    }

    fn output(&self, args: &[&str]) -> String {
        let mut command = Command::new(env!("CARGO_BIN_EXE_elx"));
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("ELX_") {
                command.env_remove(key);
            }
        }
        let output = command
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .args(["--no-icons", "--no-color", "--no-hyperlinks"])
            .args(args)
            .arg(self.0.join("files"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output.stderr);
        String::from_utf8(output.stdout).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn filenames_and_symlink_targets_cannot_inject_terminal_controls() {
    let fixture = Fixture::new();
    for mode in [vec!["-1"], vec!["-l"], vec!["-T"], vec!["-lT"]] {
        let output = fixture.output(&mode);
        assert!(!output.contains(['\x1b', '\x07', '\r']));
        assert!(output.contains("evil\\u{1b}[31m\\nFAKE"));
        assert_eq!(output.lines().count(), 2, "{output:?}");
        if mode != ["-1"] {
            assert!(output.contains("target\\u{1b}]2;injected\\u{7}\\nFAKE"));
        }
    }
}

#[test]
fn styling_and_hyperlinks_use_escaped_labels_and_encoded_paths() {
    let fixture = Fixture::new();
    for mode in [vec!["-1"], vec!["-l"], vec!["-T"]] {
        let mut args = mode;
        args.extend(["--color", "--hyperlinks"]);
        let output = fixture.output(&args);
        assert!(output.contains("evil\\u{1b}[31m\\nFAKE"));
        assert!(output.contains("evil%1B%5B31m%0AFAKE"));
        assert!(!output.contains("\x1b]2;injected"));
        assert_eq!(output.lines().count(), 2);
    }
}

#[test]
fn names_that_are_not_utf8_show_their_bytes() {
    use std::os::unix::ffi::OsStrExt;
    let fixture = Fixture::new();
    let files = fixture.0.join("files");
    for name in [&b"bad\xffname"[..], b"bad\xfename"] {
        std::fs::write(files.join(std::ffi::OsStr::from_bytes(name)), "").unwrap();
    }
    std::fs::write(files.join("real\\xffname"), "").unwrap();
    for view in ["-1", "-l", "-T"] {
        let out = fixture.output(&[view]);
        for shown in ["bad\\xffname", "bad\\xfename", "real\\\\xffname"] {
            assert!(out.contains(shown), "{view}: {shown} in {out}");
        }
        assert!(!out.contains('\u{fffd}'), "{view}: {out}");
    }
}

#[test]
fn long_and_tree_headers_have_no_trailing_blanks() {
    let fixture = Fixture::new();
    for args in [&["-l"][..], &["-lT"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_elx"))
            .env("XDG_CONFIG_HOME", fixture.0.join("no-config"))
            .args(["--no-icons", "--no-hyperlinks"])
            .args(args)
            .arg(fixture.0.join("files"))
            .output()
            .unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        let header = stdout.lines().next().unwrap_or_default();
        assert!(header.contains("Mode"), "{args:?}: {stdout}");
        assert_eq!(header, header.trim_end(), "{args:?}");
    }
}

#[test]
fn devices_show_major_and_minor_numbers() {
    let fixture = Fixture::new();
    let mut command = Command::new(env!("CARGO_BIN_EXE_elx"));
    let output = command
        .env("XDG_CONFIG_HOME", fixture.0.join("config"))
        .args(["-l", "--no-icons", "--no-color", "/dev/null"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains(" 1, 3 "), "{stdout}");
}

#[test]
fn error_messages_escape_paths() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let locked = fixture.0.join("files/locked\x1b]0;title\x07dir");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let run = |args: &[&std::ffi::OsStr]| {
        Command::new(env!("CARGO_BIN_EXE_elx"))
            .env("XDG_CONFIG_HOME", fixture.0.join("config"))
            .args(args)
            .output()
            .unwrap()
    };
    let tree = run(&["-T".as_ref(), fixture.0.join("files").as_os_str()]);
    let missing = run(&[fixture.0.join("no\x1b[2Jsuch").as_os_str()]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    for output in [tree, missing] {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!stderr.is_empty() && !stderr.contains('\x1b'), "{stderr:?}");
        assert!(stderr.contains("\\u{1b}"), "{stderr:?}");
    }
}
