use std::process::Command;

#[test]
fn print_config_shows_merged_settings() {
    let dir = std::env::temp_dir().join(format!("elx-print-config-test-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("elx")).unwrap();
    std::fs::write(
        dir.join("elx/config.toml"),
        "ignore = [\"*.log\"]\n[tree]\ngit_ignore = \"dim\"\ncollapse = [\"target\"]\n",
    )
    .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_elx"));
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("ELX_") {
            command.env_remove(key);
        }
    }
    let output = command
        .env("XDG_CONFIG_HOME", &dir)
        .args(["--print-config", "-T", "-t", "--ignore", "*.tmp"])
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    for line in [
        "# active sections: [tree], [when_not_tty]",
        "git_ignore = \"dim\"",
        "ignore = [\"*.log\", \"*.tmp\"]",
        "collapse = [\"target\"]",
        "icons = false",
        "by = \"modified\"  # descending (-t, -S)",
        "reverse = false",
    ] {
        assert!(
            stdout.lines().any(|l| l == line),
            "missing {line:?} in:\n{stdout}"
        );
    }
}

#[test]
fn mode_sections_set_depth_and_sort() {
    let dir = std::env::temp_dir().join(format!("elx-mode-keys-test-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("elx")).unwrap();
    std::fs::write(
        dir.join("elx/config.toml"),
        "[tree]\ndepth = 2\n[tree.sort]\nby = \"size\"\nreverse = true\n",
    )
    .unwrap();
    let run = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_elx"));
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("ELX_") {
                command.env_remove(key);
            }
        }
        let output = command
            .env("XDG_CONFIG_HOME", &dir)
            .arg("--print-config")
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    let tree = run(&["-T"]);
    let tree_reversed = run(&["-T", "-r"]);
    let plain = run(&[]);
    std::fs::remove_dir_all(&dir).unwrap();
    for line in ["depth = 2", "by = \"size\"", "reverse = true"] {
        assert!(
            tree.lines().any(|l| l == line),
            "missing {line:?} in:\n{tree}"
        );
    }
    assert!(tree_reversed.lines().any(|l| l == "reverse = false"));
    for line in ["# depth = unlimited", "by = \"name\"", "reverse = false"] {
        assert!(
            plain.lines().any(|l| l == line),
            "missing {line:?} in:\n{plain}"
        );
    }
}

#[test]
fn init_config_never_follows_a_symlink_and_names_the_path_in_errors() {
    let dir = std::env::temp_dir().join(format!("elx-init-config-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("cfg/elx")).unwrap();
    let target = dir.join("outside.toml");
    std::os::unix::fs::symlink(&target, dir.join("cfg/elx/config.toml")).unwrap();
    std::fs::write(dir.join("not-a-dir"), "").unwrap();
    let init = |config_home: std::path::PathBuf| {
        Command::new(env!("CARGO_BIN_EXE_elx"))
            .env("XDG_CONFIG_HOME", config_home)
            .arg("--init-config")
            .output()
            .unwrap()
    };
    let dangling = init(dir.join("cfg"));
    let blocked = init(dir.join("not-a-dir"));
    let fresh = init(dir.join("fresh"));
    let written = std::fs::read_to_string(dir.join("fresh/elx/config.toml")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(dangling.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&dangling.stderr).contains("already exists"));
    assert!(!target.exists(), "the symlink target was written");
    let stderr = String::from_utf8_lossy(&blocked.stderr);
    assert!(
        stderr.contains("cannot create directory '") && stderr.contains("not-a-dir"),
        "{stderr}"
    );
    assert!(fresh.status.success() && written.contains("[theme]"));
}

#[test]
fn completions_cover_flags_and_value_enums() {
    for shell in ["bash", "zsh", "fish"] {
        let output = Command::new(env!("CARGO_BIN_EXE_elx"))
            .args(["--completions", shell])
            .output()
            .unwrap();
        assert!(output.status.success(), "{shell}");
        let script = String::from_utf8(output.stdout).unwrap();
        for needle in ["git-ignore", "collapse", "name_natural"] {
            assert!(script.contains(needle), "{shell}: missing {needle}");
        }
    }
}
