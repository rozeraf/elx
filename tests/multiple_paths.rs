mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "elx-multi-test-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        for file in ["b.toml", "a.toml", "src/main.rs", "tests/it.rs"] {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        std::fs::create_dir_all(root.join("config")).unwrap();
        Self(root)
    }

    fn run(&self, args: &[&str]) -> (String, String, i32) {
        let mut command = common::elx();
        let output = command
            .current_dir(&self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .args(["--no-icons", "--no-color", "--no-hyperlinks", "-1"])
            .args(args)
            .output()
            .unwrap();
        (
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
            output.status.code().unwrap_or(-1),
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn files_come_first_then_each_directory_under_a_header() {
    let fixture = Fixture::new();
    let (out, _, code) = fixture.run(&["tests", "b.toml", "src", "a.toml"]);
    assert_eq!(code, 0);
    assert_eq!(out, "a.toml\nb.toml\n\nsrc:\nmain.rs\n\ntests:\nit.rs\n");
}

#[test]
fn file_operands_keep_their_path_and_a_single_directory_has_no_header() {
    let fixture = Fixture::new();
    assert_eq!(fixture.run(&["src/main.rs"]).0, "src/main.rs\n");
    assert_eq!(fixture.run(&["src"]).0, "main.rs\n");
}

#[test]
fn directory_operands_sort_by_the_path_as_given_and_empty_is_missing() {
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.0.join("z/a")).unwrap();
    std::fs::create_dir_all(fixture.0.join("b")).unwrap();
    let (out, _, _) = fixture.run(&["z/a", "b"]);
    assert_eq!(out, "b:\n\nz/a:\n");
    let (_, err, code) = fixture.run(&[""]);
    assert_eq!(code, 1);
    assert!(err.contains("cannot access ''"), "{err}");
}

#[test]
fn recursive_lists_every_directory_in_its_own_section() {
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.0.join("src/sub")).unwrap();
    std::fs::write(fixture.0.join("src/sub/deep.rs"), "").unwrap();
    std::fs::create_dir_all(fixture.0.join("src/node_modules/pkg")).unwrap();
    let (out, _, code) = fixture.run(&["-R", "src"]);
    assert_eq!(code, 0);
    assert_eq!(
        out, "src:\nnode_modules\nsub\nmain.rs\n\nsrc/sub:\ndeep.rs\n",
        "node_modules is collapsed by default, so it gets no section"
    );
    let (_, err, code) = fixture.run(&["-R", "-T", "src"]);
    assert_eq!(code, 2, "{err}");
}

#[test]
fn directory_flag_lists_operands_themselves_and_capital_a_shows_dotfiles() {
    let fixture = Fixture::new();
    std::fs::write(fixture.0.join("src/.hidden"), "").unwrap();
    assert_eq!(fixture.run(&["-d", "src", "tests"]).0, "src\ntests\n");
    assert_eq!(fixture.run(&["-A", "src"]).0, ".hidden\nmain.rs\n");
}

#[test]
fn missing_operands_are_reported_and_the_rest_is_listed() {
    let fixture = Fixture::new();
    let (out, err, code) = fixture.run(&["a.toml", "missing", "src"]);
    assert_eq!(code, 1);
    assert!(err.contains("cannot access 'missing'"), "{err}");
    assert_eq!(out, "a.toml\n\nsrc:\nmain.rs\n");
}

#[test]
fn a_symlink_operand_to_a_directory_is_followed_unless_long_or_classify() {
    let fixture = Fixture::new();
    std::os::unix::fs::symlink("src", fixture.0.join("link")).unwrap();
    assert_eq!(fixture.run(&["link"]).0, "main.rs\n");
    assert_eq!(fixture.run(&["-F", "link"]).0, "link@\n");
    let (long, _, _) = fixture.run(&["-l", "link"]);
    assert!(
        long.contains("link -> src") && !long.contains("main.rs"),
        "{long}"
    );
    let (tree, _, _) = fixture.run(&["-lT", "link"]);
    assert!(tree.contains("main.rs"), "{tree}");
}

#[test]
fn total_size_handles_nested_operands_and_hard_links_across_them() {
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.0.join("src/sub")).unwrap();
    std::fs::write(fixture.0.join("src/sub/data"), "x".repeat(100)).unwrap();
    std::fs::hard_link(fixture.0.join("src/sub/data"), fixture.0.join("tests/data")).unwrap();
    let (out, _, code) =
        fixture.run(&["-ld", "--bytes", "--total-size", "src", "src/sub", "tests"]);
    assert_eq!(code, 0);
    let size = |name: &str| {
        out.lines()
            .find(|l| l.ends_with(&format!(" {name}")))
            .and_then(|l| l.split_whitespace().nth(4))
            .map(String::from)
    };
    // The linked file counts once, under its smallest path (src/sub/data < tests/data).
    assert_eq!(size("src").as_deref(), Some("100"), "{out}");
    assert_eq!(size("src/sub").as_deref(), Some("100"), "{out}");
    assert_eq!(size("tests").as_deref(), Some("0"), "{out}");
}
