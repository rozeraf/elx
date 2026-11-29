pub mod formatter;
pub mod grid;
pub mod long;
pub mod tree;

pub use formatter::{Cell, Column, ColumnFormatter};

use crate::cli::Cli;
use crate::config::{
    Config, GitIgnoreMode, GroupDirs, HyperlinkConfig, ModeOverrides, PermissionsFormat,
    SortConfig, SortKey, When,
};
use std::io::{IsTerminal, stderr, stdout};
use terminal_size::{Width, terminal_size};

/// The width the grid fills: stdout's terminal; when stdout is piped, `COLUMNS` like ls, then the
/// terminal on stderr or stdin (`elx | less` with `one_per_line = false`), then 80.
pub fn get_terminal_width() -> usize {
    use terminal_size::terminal_size_of;
    let width = |size: Option<(Width, terminal_size::Height)>| size.map(|(Width(w), _)| w as usize);
    choose_width(
        width(terminal_size_of(stdout())),
        std::env::var("COLUMNS").ok().as_deref(),
        width(terminal_size()),
    )
}

fn choose_width(
    stdout_tty: Option<usize>,
    columns: Option<&str>,
    other_tty: Option<usize>,
) -> usize {
    stdout_tty
        .or_else(|| {
            columns
                .and_then(|c| c.trim().parse().ok())
                .filter(|w: &usize| *w > 0)
        })
        .or(other_tty)
        .unwrap_or(80)
}

/// What the output is connected to; passed in so the layering can be tested.
pub struct Terminal {
    pub is_tty: bool,
    pub no_color: bool,
    pub dumb: bool,
    /// TERM is a console without OSC 8 (`linux`, `vt100`, ...): no hyperlinks in `auto`.
    pub no_hyperlinks: bool,
    /// Called only when icons are `auto` on a terminal: it scans the font directories.
    pub nerd_font: fn() -> bool,
}

/// `linux`, `linux-16color`, `vt100`, `vt220`, ...; not `vte-256color` (VTE terminals do OSC 8).
fn console_term(term: &[u8]) -> bool {
    term == b"linux"
        || term.starts_with(b"linux-")
        || term
            .strip_prefix(b"vt")
            .is_some_and(|rest| rest.first().is_some_and(u8::is_ascii_digit))
}

impl Terminal {
    fn detect() -> Self {
        Self {
            is_tty: stdout().is_terminal(),
            no_color: std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()),
            // Like ls: no TERM at all is no more a capable terminal than TERM=dumb.
            dumb: std::env::var_os("TERM").is_none_or(|t| t.is_empty() || t == "dumb"),
            // The Linux console and VT terminals show OSC 8 hyperlinks as garbage or not at all.
            no_hyperlinks: std::env::var_os("TERM")
                .is_some_and(|t| console_term(t.as_encoded_bytes())),
            nerd_font: crate::theme::icons::nerd_font_installed,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DisplayOptions {
    pub icons: bool,
    pub color: bool,
    pub hyperlinks: HyperlinkConfig,
    pub classify: bool,
    pub git_ignore: GitIgnoreMode,
    pub show_hidden: bool,
    pub ignore_files: bool,
    pub one_per_line: bool,
    pub long_view: bool,
    pub depth: Option<usize>,
    pub ignore_globs: Vec<String>,
    pub collapse_globs: Vec<String>,
    pub hidden_summary: bool,
    pub permissions_format: PermissionsFormat,
    pub bytes: bool,
    /// Compute git status: git is on and something shows it (the git column, dim/hide, --changed,
    /// git_status sorting). Off, no repository is opened at all.
    pub git_status: bool,
    /// `[long]` columns, headers and autohide, for the long and tree views.
    pub columns: Vec<Column>,
    pub headers: bool,
    pub autohide_columns: bool,
    /// Config sort settings after the mode sections, with the CLI grouping flags applied;
    /// the other sort flags are applied in `build_sort_options`.
    pub sort: SortConfig,
}

impl DisplayOptions {
    pub fn new(config: &Config, cli: &Cli) -> Self {
        let mut options = Self::build_for(config, cli, &Terminal::detect());
        // Piped output still says what it left out, on stderr, as long as someone is watching it.
        if config.show_hidden_summary && !stdout().is_terminal() && stderr().is_terminal() {
            options.hidden_summary = true;
        }
        options
    }

    #[cfg(test)]
    fn build(config: &Config, cli: &Cli, is_tty: bool) -> Self {
        let term = Terminal {
            is_tty,
            no_color: false,
            dumb: false,
            no_hyperlinks: false,
            nerd_font: || true,
        };
        Self::build_for(config, cli, &term)
    }

    fn build_for(config: &Config, cli: &Cli, term: &Terminal) -> Self {
        let is_tty = term.is_tty;
        // Layers: config, [long], [all], [tree], [when_not_tty], then explicit CLI flags (which always win).
        let mut icons = config.icons;
        let mut color = config.color;
        let mut hyperlinks = config.hyperlinks.clone();
        let mut classify = config.classify;
        let mut git_ignore = config.git_ignore;
        let mut depth = config.depth.map(std::num::NonZeroUsize::get);
        let mut one_per_line = false;
        let long_view = cli.long;
        let mut ignore_globs = config.ignore.clone();
        let mut collapse_globs = config.collapse.clone();
        let mut sort = config.sort.clone();

        let long_mode = config.long.mode();
        let not_tty_mode = config.when_not_tty.with_non_tty_defaults();
        let active_modes: [(bool, &ModeOverrides); 4] = [
            (cli.long, &long_mode),
            (cli.show_hidden(), &config.all),
            (cli.tree, &config.tree),
            (!is_tty, &not_tty_mode),
        ];
        for (_, mode) in active_modes.into_iter().filter(|(on, _)| *on) {
            icons = mode.icons.unwrap_or(icons);
            color = mode.color.unwrap_or(color);
            classify = mode.classify.unwrap_or(classify);
            git_ignore = mode.git_ignore.unwrap_or(git_ignore);
            one_per_line = mode.one_per_line.unwrap_or(one_per_line);
            depth = mode.depth.map(std::num::NonZeroUsize::get).or(depth);
            mode.hyperlinks.apply(&mut hyperlinks);
            sort.group_dirs = mode.group_dirs.unwrap_or(sort.group_dirs);
            mode.sort.apply(&mut sort);
            if let Some(globs) = &mode.ignore {
                ignore_globs = globs.clone();
            }
            if let Some(globs) = &mode.collapse {
                collapse_globs = globs.clone();
            }
        }

        // An explicit always/never wins over everything; auto and the config value are checked
        // against the terminal. NO_COLOR only affects colors, per no-color.org.
        let icons = match cli.icons_overridden().unwrap_or(icons) {
            When::Always => true,
            When::Never => false,
            When::Auto => term.is_tty && !term.dumb && (term.nerd_font)(),
        };
        let color = match cli.color_overridden() {
            Some(When::Always) => true,
            Some(When::Never) => false,
            Some(When::Auto) => term.is_tty && !term.no_color && !term.dumb,
            None => color && !term.no_color && !term.dumb,
        };
        hyperlinks.enabled = match cli.hyperlinks_overridden() {
            Some(When::Always) => true,
            Some(When::Never) => false,
            Some(When::Auto) => term.is_tty && !term.dumb && !term.no_hyperlinks,
            None => hyperlinks.enabled && term.is_tty && !term.dumb && !term.no_hyperlinks,
        };
        if cli.classify {
            classify = true;
        }
        let unrestricted = cli.unrestricted();
        if unrestricted {
            git_ignore = GitIgnoreMode::Show;
        }
        if cli.no_git_ignore {
            git_ignore = GitIgnoreMode::Show;
        }
        if let Some(mode) = cli.git_ignore {
            git_ignore = mode;
        }
        if cli.one_per_line {
            one_per_line = true;
        }
        if cli.depth.is_some() {
            depth = cli.depth;
        }

        if cli.no_config_ignore || unrestricted {
            ignore_globs.clear();
        }
        ignore_globs.extend(cli.ignore.clone());
        if cli.no_collapse {
            collapse_globs.clear();
        }
        collapse_globs.extend(cli.collapse.clone());

        if cli.dirs_first {
            sort.group_dirs = GroupDirs::First;
        } else if cli.dirs_last {
            sort.group_dirs = GroupDirs::Last;
        } else if cli.dirs_mixed {
            sort.group_dirs = GroupDirs::Mixed;
        }

        let mut permissions_format = config.long.permissions_format;
        if cli.octal {
            permissions_format = PermissionsFormat::Octal;
        }

        let git_on = if cli.no_git {
            false
        } else {
            cli.git || config.git
        };
        let mut columns = config.long.columns.clone();
        if !git_on {
            // Nothing is known about git: hiding or dimming "ignored" entries would be a guess.
            git_ignore = GitIgnoreMode::Show;
            columns.retain(|c| *c != Column::Git);
        }
        let git_sort =
            [Some(sort.by), sort.secondary_by, cli.sort].contains(&Some(SortKey::GitStatus));
        let git_status = git_on
            && (cli.changed
                || git_ignore != GitIgnoreMode::Show
                || git_sort
                || (long_view && columns.contains(&Column::Git)));

        Self {
            icons,
            color,
            hyperlinks,
            classify,
            git_ignore,
            show_hidden: cli.show_hidden(),
            ignore_files: !unrestricted,
            one_per_line,
            long_view,
            depth,
            ignore_globs,
            collapse_globs,
            hidden_summary: config.show_hidden_summary && is_tty,
            permissions_format,
            bytes: cli.bytes,
            git_status,
            columns,
            headers: config.long.headers,
            autohide_columns: config.long.autohide_columns,
            sort,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DisplayOptions;
    use crate::cli::Cli;
    use crate::config::{Config, GitIgnoreMode, ModeOverrides};
    use clap::Parser;

    fn config() -> Config {
        Config {
            classify: false,
            git_ignore: GitIgnoreMode::Hide,
            ignore: vec!["*.log".into()],
            all: ModeOverrides {
                classify: Some(true),
                color: Some(false),
                ..Default::default()
            },
            tree: ModeOverrides {
                color: Some(true),
                git_ignore: Some(GitIgnoreMode::Dim),
                ignore: Some(vec!["target".into()]),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn opts(args: &[&str], is_tty: bool) -> DisplayOptions {
        let cli = Cli::try_parse_from(std::iter::once("elx").chain(args.iter().copied())).unwrap();
        DisplayOptions::build(&config(), &cli, is_tty)
    }

    #[test]
    fn no_mode_uses_base_config() {
        let o = opts(&[], true);
        assert!(!o.classify && o.color);
        assert_eq!(o.git_ignore, GitIgnoreMode::Hide);
        assert_eq!(o.ignore_globs, ["*.log"]);
    }

    #[test]
    fn all_mode_overrides_only_its_keys() {
        let o = opts(&["-a"], true);
        assert!(o.classify && !o.color);
        assert_eq!(o.git_ignore, GitIgnoreMode::Hide);
        assert_eq!(o.ignore_globs, ["*.log"]);
    }

    #[test]
    fn tree_mode_replaces_ignore_list() {
        let o = opts(&["-T"], true);
        assert_eq!(o.git_ignore, GitIgnoreMode::Dim);
        assert_eq!(o.ignore_globs, ["target"]);
    }

    #[test]
    fn tree_applies_after_all() {
        let o = opts(&["-aT"], true);
        assert!(o.classify && o.color);
        assert_eq!(o.git_ignore, GitIgnoreMode::Dim);
    }

    #[test]
    fn non_tty_overrides_modes() {
        let o = opts(&["-T"], false);
        assert!(!o.color);
    }

    #[test]
    fn non_tty_defaults_apply_without_section() {
        let cli = Cli::try_parse_from(["elx"]).unwrap();
        let o = DisplayOptions::build(&Config::default(), &cli, false);
        assert!(!o.icons && !o.color && !o.hyperlinks.enabled && o.one_per_line);
    }

    #[test]
    fn non_tty_section_keeps_defaults_for_unset_keys() {
        let mut cfg = config();
        cfg.when_not_tty = ModeOverrides {
            color: Some(true),
            ..Default::default()
        };
        let cli = Cli::try_parse_from(["elx"]).unwrap();
        let o = DisplayOptions::build(&cfg, &cli, false);
        assert!(o.color, "set explicitly");
        assert!(
            !o.icons && o.one_per_line,
            "unset keys keep the non-terminal defaults"
        );
    }

    #[test]
    fn no_git_ignore_flag_overrides_dim() {
        assert_eq!(opts(&["-T", "-G"], true).git_ignore, GitIgnoreMode::Show);
    }

    #[test]
    fn collapse_follows_modes_and_cli() {
        let mut cfg = config();
        cfg.collapse = vec![".git".into()];
        cfg.tree.collapse = Some(vec!["target".into()]);
        let build = |args: &[&str]| {
            let cli =
                Cli::try_parse_from(std::iter::once("elx").chain(args.iter().copied())).unwrap();
            DisplayOptions::build(&cfg, &cli, true).collapse_globs
        };
        assert_eq!(build(&[]), [".git"]);
        assert_eq!(build(&["-T"]), ["target"]);
        assert_eq!(build(&["-T", "--collapse", "dist"]), ["target", "dist"]);
        assert!(build(&["-T", "--no-collapse"]).is_empty());
    }

    #[test]
    fn unrestricted_disables_all_filters_but_keeps_explicit_flags() {
        for args in [&["-u"][..], &["-aa"], &["--all", "--all"]] {
            let o = opts(args, true);
            assert!(o.show_hidden && !o.ignore_files, "{args:?}");
            assert_eq!(o.git_ignore, GitIgnoreMode::Show);
            assert!(o.ignore_globs.is_empty());
            assert!(o.classify, "[all] applies with {args:?}");
        }
        let o = opts(&["-u", "--git-ignore", "dim", "--ignore", "*.tmp"], true);
        assert_eq!(o.git_ignore, GitIgnoreMode::Dim);
        assert_eq!(o.ignore_globs, ["*.tmp"]);
        let o = opts(&["-a"], true);
        assert!(o.show_hidden && o.ignore_files);
        assert_eq!(o.git_ignore, GitIgnoreMode::Hide);
    }

    #[test]
    fn no_config_ignore_keeps_cli_patterns() {
        let o = opts(&["--no-config-ignore", "--ignore", "*.tmp"], true);
        assert_eq!(o.ignore_globs, ["*.tmp"]);
        assert!(o.ignore_files);
    }

    #[test]
    fn cli_flags_override_modes() {
        let o = opts(&["-a", "--color", "--ignore", "*.tmp"], true);
        assert!(o.color);
        assert_eq!(o.ignore_globs, ["*.log", "*.tmp"]);
    }

    #[test]
    fn group_dirs_per_view() {
        use crate::config::GroupDirs;
        let mut cfg = config();
        cfg.sort.group_dirs = GroupDirs::First;
        cfg.long.group_dirs = Some(GroupDirs::Mixed);
        cfg.tree.group_dirs = Some(GroupDirs::Last);
        let build = |args: &[&str]| {
            let cli =
                Cli::try_parse_from(std::iter::once("elx").chain(args.iter().copied())).unwrap();
            DisplayOptions::build(&cfg, &cli, true).sort.group_dirs
        };
        assert_eq!(build(&[]), GroupDirs::First);
        assert_eq!(build(&["-l"]), GroupDirs::Mixed);
        assert_eq!(build(&["-T"]), GroupDirs::Last);
        assert_eq!(build(&["-lT"]), GroupDirs::Last);
        assert_eq!(build(&["-lT", "--dirs-first"]), GroupDirs::First);
        assert_eq!(build(&["-l", "--dirs-last"]), GroupDirs::Last);
    }

    #[test]
    fn depth_hyperlinks_and_sort_per_mode() {
        use crate::config::{GroupDirs, SortKey};
        let mut cfg = config();
        cfg.depth = std::num::NonZeroUsize::new(5);
        cfg.tree.depth = std::num::NonZeroUsize::new(2);
        cfg.tree.hyperlinks.files = Some(false);
        cfg.tree.sort.by = Some(SortKey::Size);
        cfg.tree.group_dirs = Some(GroupDirs::Last);
        cfg.tree.sort.group_dirs = Some(GroupDirs::Mixed);
        cfg.long.hyperlinks.enabled = Some(false);
        let build = |args: &[&str]| {
            let cli =
                Cli::try_parse_from(std::iter::once("elx").chain(args.iter().copied())).unwrap();
            DisplayOptions::build(&cfg, &cli, true)
        };
        let o = build(&[]);
        assert_eq!(o.depth, Some(5));
        assert!(o.hyperlinks.enabled && o.hyperlinks.files);
        assert_eq!(o.sort.by, SortKey::Name);
        let o = build(&["-T"]);
        assert_eq!(o.depth, Some(2));
        assert!(o.hyperlinks.enabled && !o.hyperlinks.files);
        assert_eq!(o.sort.by, SortKey::Size);
        assert_eq!(o.sort.group_dirs, GroupDirs::Mixed, "sort.group_dirs wins");
        assert!(!o.sort.reverse);
        assert_eq!(build(&["-T", "-L", "3"]).depth, Some(3));
        assert!(!build(&["-l"]).hyperlinks.enabled);
        assert!(build(&["-l", "--hyperlinks"]).hyperlinks.enabled);
    }

    #[test]
    fn terminal_decides_auto_and_unset_values() {
        use super::Terminal;
        let build = |args: &[&str], term: Terminal| {
            let cli =
                Cli::try_parse_from(std::iter::once("elx").chain(args.iter().copied())).unwrap();
            DisplayOptions::build_for(&Config::default(), &cli, &term)
        };
        let tty = || Terminal {
            is_tty: true,
            no_color: false,
            dumb: false,
            no_hyperlinks: false,
            nerd_font: || true,
        };
        let o = build(&[], tty());
        assert!(o.icons && o.color && o.hyperlinks.enabled);
        let o = build(
            &[],
            Terminal {
                nerd_font: || false,
                ..tty()
            },
        );
        assert!(!o.icons, "no Nerd Font, no icons");
        let o = build(
            &[],
            Terminal {
                no_color: true,
                ..tty()
            },
        );
        assert!(!o.color && o.icons, "NO_COLOR only turns colors off");
        assert!(
            build(
                &["--color"],
                Terminal {
                    no_color: true,
                    ..tty()
                }
            )
            .color
        );
        let o = build(
            &[],
            Terminal {
                dumb: true,
                ..tty()
            },
        );
        assert!(!o.color && !o.icons && !o.hyperlinks.enabled);
        let console = || Terminal {
            no_hyperlinks: true,
            ..tty()
        };
        let o = build(&[], console());
        assert!(
            o.color && !o.hyperlinks.enabled,
            "TERM=linux: colors yes, hyperlinks no"
        );
        assert!(
            build(&["--hyperlinks=always"], console())
                .hyperlinks
                .enabled
        );
        let pipe = || Terminal {
            is_tty: false,
            ..tty()
        };
        let o = build(&["--color=auto", "--icons=auto"], pipe());
        assert!(!o.color && !o.icons);
        let o = build(
            &["--color=always", "--icons", "--hyperlinks=always"],
            pipe(),
        );
        assert!(o.color && o.icons && o.hyperlinks.enabled);
        let o = build(&["--color", "--no-color"], tty());
        assert!(!o.color, "the later flag wins");
        assert!(!build(&["--icons=never"], tty()).icons);
    }

    #[test]
    fn console_terms_are_the_linux_console_and_vt_models() {
        use super::console_term;
        for t in ["linux", "linux-16color", "vt100", "vt220-am"] {
            assert!(console_term(t.as_bytes()), "{t}");
        }
        for t in ["vte-256color", "vt", "xterm-256color", "linuxish", ""] {
            assert!(!console_term(t.as_bytes()), "{t}");
        }
    }

    #[test]
    fn grid_width_prefers_the_terminal_then_columns() {
        use super::choose_width;
        assert_eq!(choose_width(Some(120), Some("40"), Some(90)), 120);
        assert_eq!(
            choose_width(None, Some("40"), Some(90)),
            40,
            "piped: COLUMNS"
        );
        assert_eq!(choose_width(None, Some("0"), Some(90)), 90, "0 is no width");
        assert_eq!(choose_width(None, Some("wide"), None), 80);
        assert_eq!(choose_width(None, None, None), 80);
    }

    #[test]
    fn git_status_is_computed_only_when_something_shows_it() {
        let build = |cfg: &Config, args: &[&str]| {
            let cli =
                Cli::try_parse_from(std::iter::once("elx").chain(args.iter().copied())).unwrap();
            DisplayOptions::build(cfg, &cli, true)
        };
        let cfg = Config::default();
        assert!(build(&cfg, &[]).git_status, "dim needs the ignored entries");
        assert!(!build(&cfg, &["-G"]).git_status, "nothing shows it");
        assert!(build(&cfg, &["-G", "-l"]).git_status, "the git column");
        assert!(build(&cfg, &["-G", "--changed"]).git_status);
        assert!(build(&cfg, &["-G", "--sort", "git_status"]).git_status);
        let mut no_git_column = Config::default();
        no_git_column
            .long
            .columns
            .retain(|c| *c != super::Column::Git);
        assert!(!build(&no_git_column, &["-G", "-l"]).git_status);

        let off = build(&cfg, &["-l", "--no-git"]);
        assert!(!off.git_status && off.git_ignore == GitIgnoreMode::Show);
        assert!(!off.columns.contains(&super::Column::Git));
        let config_off = Config {
            git: false,
            ..Default::default()
        };
        assert!(!build(&config_off, &["-l"]).git_status);
        assert!(build(&config_off, &["-l", "--git"]).git_status);
        assert!(
            !build(&cfg, &["--git", "--no-git", "-l"]).git_status,
            "the later one wins"
        );
    }

    #[test]
    fn long_section_is_a_mode_section() {
        let mut cfg = config();
        cfg.long.classify = Some(true);
        cfg.long.color = Some(false);
        let cli = Cli::try_parse_from(["elx", "-l"]).unwrap();
        let o = DisplayOptions::build(&cfg, &cli, true);
        assert!(o.classify && !o.color);
        let cli = Cli::try_parse_from(["elx", "-la"]).unwrap();
        assert!(DisplayOptions::build(&cfg, &cli, true).classify);
        let cli = Cli::try_parse_from(["elx"]).unwrap();
        assert!(!DisplayOptions::build(&cfg, &cli, true).classify);
    }
}
