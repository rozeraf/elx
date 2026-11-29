mod common;

use std::path::PathBuf;

struct ConfigDir(PathBuf);

impl ConfigDir {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("elx-theme-test-{name}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("elx/themes")).unwrap();
        std::fs::create_dir_all(dir.join("listing/sub")).unwrap();
        Self(dir)
    }

    fn write(&self, path: &str, content: &str) {
        std::fs::write(self.0.join("elx").join(path), content).unwrap();
    }

    fn run(&self, args: &[&str]) -> std::process::Output {
        let mut command = common::elx();
        command
            .env("XDG_CONFIG_HOME", &self.0)
            // The temp dir may sit inside an ignored path of some repository: dimmed names would
            // change the exact SGR these tests compare.
            .args([
                "--color=always",
                "--no-icons",
                "--no-hyperlinks",
                "--git-ignore=show",
            ])
            .args(args)
            .arg(self.0.join("listing"))
            .output()
            .unwrap()
    }

    fn stdout(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }
}

impl Drop for ConfigDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

const BUILTIN_DIR: &str = "\x1b[1;94msub\x1b[0m";
const RED_DIR: &str = "\x1b[31msub\x1b[0m";
const UNDERLINED_DIR: &str = "\x1b[4msub\x1b[0m";
const YELLOW_DIR: &str = "\x1b[33msub\x1b[0m";

#[test]
fn theme_layers_and_flags() {
    let dir = ConfigDir::new("layers");
    assert!(dir.stdout(&[]).contains(BUILTIN_DIR));

    dir.write("theme.toml", "[colors]\ndir = \"red\"\n");
    assert!(
        dir.stdout(&[]).contains(RED_DIR),
        "theme.toml next to the config"
    );

    dir.write("config.toml", "[theme.colors]\ndir = \"yellow\"\n");
    assert!(
        dir.stdout(&[]).contains(YELLOW_DIR),
        "config keys over the theme file"
    );

    dir.write("themes/mono.toml", "[colors]\ndir = \"ul\"\n");
    assert!(
        dir.stdout(&["--theme", "mono"]).contains(UNDERLINED_DIR),
        "--theme over config keys"
    );
    let path = dir.0.join("elx/themes/mono.toml");
    assert!(
        dir.stdout(&["--theme", path.to_str().unwrap()])
            .contains(UNDERLINED_DIR)
    );
    assert!(dir.stdout(&["--no-theme"]).contains(BUILTIN_DIR));
    assert!(
        dir.stdout(&["--theme", "mono", "--no-theme"])
            .contains(BUILTIN_DIR)
    );

    dir.write("config.toml", "[theme]\nfile = \"mono\"\n");
    assert!(
        dir.stdout(&[]).contains(UNDERLINED_DIR),
        "[theme] file by name"
    );
}

#[test]
fn theme_icons_override_the_builtin_tables() {
    let dir = ConfigDir::new("icons");
    std::fs::write(dir.0.join("listing/main.rs"), "").unwrap();
    dir.write(
        "theme.toml",
        "[icons]\ndir = \"D\"\n[icons.extensions]\nrs = \"R\"\n",
    );
    dir.write("config.toml", "[theme.icons.dirs]\nsub = \"S\"\n");
    let output = common::elx()
        .env("XDG_CONFIG_HOME", &dir.0)
        .args(["--no-color", "--icons=always", "-1"])
        .arg(dir.0.join("listing"))
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout, "S sub\nR main.rs\n");
}

#[test]
fn ls_colors_is_an_opt_in_layer_under_the_theme_file() {
    let dir = ConfigDir::new("ls-colors");
    let run = |args: &[&str]| {
        let output = common::elx()
            .env("XDG_CONFIG_HOME", &dir.0)
            .env("LS_COLORS", "di=01;31:ln=target:*.md=35")
            // The temp dir may sit inside an ignored path of some repository: dimmed names would
            // change the exact SGR these tests compare.
            .args([
                "--color=always",
                "--no-icons",
                "--no-hyperlinks",
                "--git-ignore=show",
            ])
            .args(args)
            .arg(dir.0.join("listing"))
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap()
    };
    std::fs::write(dir.0.join("listing/notes.md"), "").unwrap();
    assert!(run(&[]).contains(BUILTIN_DIR), "off by default");
    dir.write("config.toml", "[theme]\nls_colors = true\n");
    let listing = run(&[]);
    assert!(listing.contains("\x1b[1;31msub\x1b[0m"), "{listing:?}");
    assert!(listing.contains("\x1b[35mnotes.md\x1b[0m"), "{listing:?}");
    assert!(run(&["--no-theme"]).contains(BUILTIN_DIR));
    dir.write("theme.toml", "[colors]\ndir = \"ul\"\n");
    let listing = run(&[]);
    assert!(
        listing.contains(UNDERLINED_DIR),
        "the theme file wins: {listing:?}"
    );
    assert!(
        listing.contains("\x1b[35mnotes.md"),
        "keys it does not set stay: {listing:?}"
    );
}

#[test]
fn missing_themes() {
    let dir = ConfigDir::new("missing");
    dir.write("themes/mono.toml", "");
    let output = dir.run(&["--theme", "nope"]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("theme 'nope' not found (available: mono)"),
        "{stderr}"
    );

    dir.write("config.toml", "[theme]\nfile = \"gone.toml\"\n");
    let output = dir.run(&[]);
    assert!(output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("`theme.file`: theme file"), "{stderr}");
    assert!(String::from_utf8_lossy(&output.stdout).contains(BUILTIN_DIR));
}

#[test]
fn print_theme_round_trips() {
    let dir = ConfigDir::new("print");
    dir.write(
        "config.toml",
        "[theme.colors]\ndir = \"red\"\n[theme.colors.extensions]\n\"tar.gz\" = \"blue\"\n",
    );
    let printed = dir.stdout(&["--print-theme"]);
    assert!(
        printed.contains("dir = \"red\"\n") && printed.contains("\"tar.gz\" = \"blue\"\n"),
        "{printed}"
    );
    std::fs::remove_file(dir.0.join("elx/config.toml")).unwrap();
    dir.write("theme.toml", &printed);
    assert_eq!(
        dir.stdout(&["--print-theme"])
            .lines()
            .skip(1)
            .collect::<Vec<_>>(),
        printed.lines().skip(1).collect::<Vec<_>>()
    );
    assert!(dir.run(&[]).stderr.is_empty());
}
