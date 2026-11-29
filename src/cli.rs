use crate::config::{GitIgnoreMode, SortKey, When};
use clap::Parser;
use std::time::{Duration, SystemTime};

/// `--x[=WHEN]` and `--no-x` override each other; the later one is the one that is set.
fn when(flag: Option<When>, no: bool) -> Option<When> {
    if no { Some(When::Never) } else { flag }
}

#[derive(Parser, Debug)]
// -h is not help: `ls -lh` muscle memory must keep working through an alias.
// args_override_self: `alias ls='elx -l'` then `ls -l` repeats a flag, which ls accepts.
#[command(
    name = "elx",
    version,
    disable_help_flag = true,
    args_override_self = true
)]
#[command(
    about = "A fast, configurable ls replacement with git status, tree view and gitignore-aware filtering",
    long_about = None
)]
pub struct Cli {
    /// Directories or files to list
    // OsString, not PathBuf: clap rejects an empty PathBuf, while ls reports `ls ''` as missing.
    #[arg(default_value = ".", value_name = "PATH")]
    pub paths: Vec<std::ffi::OsString>,

    /// Print help
    #[arg(long, action = clap::ArgAction::Help)]
    pub help: Option<bool>,

    /// Accepted for ls compatibility; sizes are human-readable unless --bytes
    #[arg(short = 'h', hide = true)]
    pub human_readable: bool,

    /// Use long listing format (includes Git status)
    #[arg(short = 'l', long)]
    pub long: bool,

    /// Show hidden files; repeat (-aa) to disable all filtering like -u
    #[arg(short = 'a', long, action = clap::ArgAction::Count)]
    pub all: u8,

    /// Show hidden files, like -a (elx never lists . and ..)
    #[arg(short = 'A', long = "almost-all")]
    pub almost_all: bool,

    /// List directories themselves, not their contents
    #[arg(short = 'd', long = "directory")]
    pub directory: bool,

    /// List subdirectories recursively, one section per directory (like ls -R)
    #[arg(short = 'R', long, conflicts_with_all = ["tree", "depth"])]
    pub recursive: bool,

    /// Disable all filtering: hidden files, .gitignore, ignore files and config ignore patterns
    #[arg(short = 'u', long)]
    pub unrestricted: bool,

    /// Display output as a tree
    #[arg(short = 'T', long)]
    pub tree: bool,

    /// Maximum recursion depth for tree view, at least 1 (implies --tree)
    #[arg(short = 'L', long, value_parser = parse_depth)]
    pub depth: Option<usize>,

    /// Do not display icons
    #[arg(long, overrides_with = "icons")]
    pub no_icons: bool,

    /// Icons: auto (Nerd Font installed and a terminal), always, never
    #[arg(long, value_name = "WHEN", num_args = 0..=1, require_equals = true, default_missing_value = "always", overrides_with = "no_icons")]
    pub icons: Option<When>,

    /// Do not use colors in output
    #[arg(long, overrides_with = "color")]
    pub no_color: bool,

    /// Colors: auto (a terminal, no NO_COLOR, TERM set and not dumb), always, never
    #[arg(long, value_name = "WHEN", num_args = 0..=1, require_equals = true, default_missing_value = "always", overrides_with = "no_color")]
    pub color: Option<When>,

    /// Do not use hyperlinks in output
    #[arg(long, overrides_with = "hyperlinks")]
    pub no_hyperlinks: bool,

    /// Hyperlinks (OSC 8): auto (a terminal, TERM set and not dumb, linux or vt*), always, never
    #[arg(long, value_name = "WHEN", num_args = 0..=1, require_equals = true, default_missing_value = "always", overrides_with = "no_hyperlinks")]
    pub hyperlinks: Option<When>,

    /// Append indicator (one of /@*|=) to entries, like ls -F
    #[arg(short = 'F', long)]
    pub classify: bool,

    /// Do not respect .gitignore files (same as --git-ignore=show)
    // `--nogit` is an old spelling, kept working but not shown next to the unrelated --no-git.
    #[arg(short = 'G', long, alias = "nogit", conflicts_with = "git_ignore")]
    pub no_git_ignore: bool,

    /// No git at all: no repository is opened, no git column, gitignored entries look like any other
    #[arg(long, overrides_with = "git")]
    pub no_git: bool,

    /// Use git even if the config says git = false
    #[arg(long, overrides_with = "no_git")]
    pub git: bool,

    /// What to do with entries matched by .gitignore (overrides config)
    #[arg(long, value_name = "MODE", value_enum)]
    pub git_ignore: Option<GitIgnoreMode>,

    /// Display one entry per line
    #[arg(short = '1', long = "one-per-line")]
    pub one_per_line: bool,

    /// Show only files matching these patterns (gitignore syntax); with -D, match directories instead
    #[arg(long, value_delimiter = ',', value_name = "GLOBS")]
    pub only: Vec<String>,

    /// Show only directories
    #[arg(short = 'D', long, conflicts_with = "files_only")]
    pub dirs_only: bool,

    /// Show only non-directories (in tree view, directories that contain them stay)
    #[arg(long)]
    pub files_only: bool,

    /// Show only entries with git changes (U, M, A, D, ?) and the directories containing them.
    /// Deleted files are gone from disk, so only their directories show up
    #[arg(long)]
    pub changed: bool,

    /// Show only files larger than SIZE: bytes, or with K, M, G, T (1024-based), e.g. 1.5M; with -D, directories
    #[arg(long, value_name = "SIZE", value_parser = parse_size)]
    pub larger: Option<u64>,

    /// Show only files smaller than SIZE; with -D, directories
    #[arg(long, value_name = "SIZE", value_parser = parse_size)]
    pub smaller: Option<u64>,

    /// Show only files modified within AGE (30m, 2h, 3d, 1w) or since DATE (2026-11-01, "2026-11-01 14:00"); with -D, directories
    #[arg(long, value_name = "AGE|DATE", value_parser = parse_time)]
    pub newer: Option<SystemTime>,

    /// Show only files modified before AGE ago or before DATE; with -D, directories
    #[arg(long, value_name = "AGE|DATE", value_parser = parse_time)]
    pub older: Option<SystemTime>,

    /// Apply named filter profiles from the config ([filter.NAME] with only and ignore), e.g. "rust,docs"
    #[arg(long, value_delimiter = ',', value_name = "NAMES")]
    pub filter: Vec<String>,

    /// Show a directory's size as the total of everything under it; also used by -S and --larger/--smaller. Walks every subtree: slow on big trees
    #[arg(long)]
    pub total_size: bool,

    /// Exact sizes in bytes in the long view, instead of 1.5 K
    #[arg(long)]
    pub bytes: bool,

    /// Do not apply ignore patterns from the config file (--ignore still applies)
    #[arg(long)]
    pub no_config_ignore: bool,

    /// Ignore patterns (gitignore syntax, later wins, !pattern re-includes), e.g. "*.json,node_modules"
    #[arg(long, value_delimiter = ',')]
    pub ignore: Vec<String>,

    /// Show these directories in tree view without descending into them (glob), e.g. "target,node_modules"
    #[arg(long, value_delimiter = ',', conflicts_with = "no_collapse")]
    pub collapse: Vec<String>,

    /// Expand every directory in tree view, ignoring configured collapse patterns
    #[arg(long)]
    pub no_collapse: bool,

    /// Show permissions in octal format (e.g. 4755). Overrides config.
    #[arg(long, short = 'o')]
    pub octal: bool,

    /// Sort by key
    #[arg(long, value_name = "KEY", value_enum, overrides_with_all = ["sort_time", "sort_size", "sort_extension", "sort_natural", "sort_none"])]
    pub sort: Option<SortKey>,

    /// Sort by modification time, newest first (shorthand: --sort=modified --reverse)
    #[arg(short = 't', overrides_with_all = ["sort", "sort_size", "sort_extension", "sort_natural", "sort_none"])]
    pub sort_time: bool,

    /// Sort by size, largest first (shorthand: --sort=size --reverse)
    #[arg(short = 'S', overrides_with_all = ["sort", "sort_time", "sort_extension", "sort_natural", "sort_none"])]
    pub sort_size: bool,

    /// Sort by file extension (shorthand: --sort=extension)
    #[arg(short = 'X', overrides_with_all = ["sort", "sort_time", "sort_size", "sort_natural", "sort_none"])]
    pub sort_extension: bool,

    /// Natural sort of version numbers (shorthand: --sort=name_natural)
    #[arg(short = 'v', overrides_with_all = ["sort", "sort_time", "sort_size", "sort_extension", "sort_none"])]
    pub sort_natural: bool,

    /// No sorting, filesystem order (shorthand: --sort=none)
    #[arg(short = 'U', overrides_with_all = ["sort", "sort_time", "sort_size", "sort_extension", "sort_natural"])]
    pub sort_none: bool,

    /// Reverse sort order
    #[arg(short = 'r', long)]
    pub reverse: bool,

    /// List directories before files (overrides config)
    #[arg(long, conflicts_with_all = ["dirs_last", "dirs_mixed"])]
    pub dirs_first: bool,

    /// List directories after files (overrides config)
    #[arg(long, conflicts_with_all = ["dirs_first", "dirs_mixed"])]
    pub dirs_last: bool,

    /// Do not group directories (overrides config)
    #[arg(long, conflicts_with_all = ["dirs_first", "dirs_last"])]
    pub dirs_mixed: bool,

    /// Show dotfiles before regular entries within their group
    #[arg(long)]
    pub dotfiles_first: bool,

    /// Case-sensitive name sorting (overrides config ignore_case = true)
    #[arg(long)]
    pub case_sensitive: bool,

    /// Generate a default configuration file
    #[arg(long)]
    pub init_config: bool,

    /// Print a shell completion script (bash, zsh, fish, elvish, powershell) and exit
    #[arg(long, value_name = "SHELL")]
    pub completions: Option<clap_complete::Shell>,

    /// Print the man page (roff) and exit; for packaging
    #[arg(long, hide = true)]
    pub man: bool,

    /// Print the settings in effect for this invocation (config, sections and flags merged) and exit
    #[arg(long)]
    pub print_config: bool,

    /// Theme file: a path, or a name from ~/.config/elx/themes/; wins over [theme] in the config
    #[arg(long, value_name = "NAME|PATH", overrides_with = "no_theme")]
    pub theme: Option<String>,

    /// Use the built-in theme: no theme file, no [theme] keys from the config
    #[arg(long, overrides_with = "theme")]
    pub no_theme: bool,

    /// Print the theme in effect as a theme file and exit
    #[arg(long)]
    pub print_theme: bool,
}

fn parse_depth(value: &str) -> Result<usize, String> {
    match value.parse::<usize>() {
        Ok(0) => Err("must be at least 1".to_string()),
        Ok(depth) => Ok(depth),
        Err(err) => Err(err.to_string()),
    }
}

fn parse_size(value: &str) -> Result<u64, String> {
    let invalid =
        || "expected a number of bytes, optionally with K, M, G or T (1024-based)".to_string();
    let lower = value.to_ascii_lowercase();
    let number = lower
        .strip_suffix("ib")
        .or_else(|| lower.strip_suffix('b'))
        .unwrap_or(&lower);
    let (digits, shift) = match number.as_bytes().last() {
        Some(b'k') => (&number[..number.len() - 1], 10),
        Some(b'm') => (&number[..number.len() - 1], 20),
        Some(b'g') => (&number[..number.len() - 1], 30),
        Some(b't') => (&number[..number.len() - 1], 40),
        _ => (number, 0),
    };
    // f64 also parses "inf", "nan" and exponents; only plain decimals are sizes.
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return Err(invalid());
    }
    let count: f64 = digits.parse().map_err(|_| invalid())?;
    Ok((count * (1u64 << shift) as f64) as u64)
}

fn parse_time(value: &str) -> Result<SystemTime, String> {
    parse_time_at(value, SystemTime::now())
}

/// An age counts back from `now`; a date is local time, midnight when no time is given.
fn parse_time_at(value: &str, now: SystemTime) -> Result<SystemTime, String> {
    use chrono::{Local, NaiveDate, NaiveDateTime, TimeZone};
    let invalid = || {
        "expected an age (30s, 30m, 2h, 3d, 1w) or a local date (2026-11-01, \"2026-11-01 14:00\")"
            .to_string()
    };
    let date = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M")
        .ok()
        .or_else(|| {
            NaiveDate::parse_from_str(value, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(0, 0, 0))
        });
    if let Some(date) = date {
        // A time skipped by a DST change does not exist; such a date is rejected.
        return Local
            .from_local_datetime(&date)
            .earliest()
            .map(SystemTime::from)
            .ok_or_else(invalid);
    }
    let split = value
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(value.len());
    let (count, unit) = value.split_at(split);
    let count: u64 = count.parse().map_err(|_| invalid())?;
    let seconds = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86_400,
        "w" => 604_800,
        _ => return Err(invalid()),
    };
    now.checked_sub(Duration::from_secs(count.saturating_mul(seconds)))
        .ok_or_else(invalid)
}

impl Cli {
    pub fn unrestricted(&self) -> bool {
        self.unrestricted || self.all >= 2
    }

    pub fn show_hidden(&self) -> bool {
        self.all > 0 || self.almost_all || self.unrestricted()
    }

    pub fn icons_overridden(&self) -> Option<When> {
        when(self.icons, self.no_icons)
    }

    pub fn color_overridden(&self) -> Option<When> {
        when(self.color, self.no_color)
    }

    pub fn hyperlinks_overridden(&self) -> Option<When> {
        when(self.hyperlinks, self.no_hyperlinks)
    }

    /// Returns the sort key and whether it forces reverse (`-t`, `-S` list newest/largest first).
    pub fn resolve_sort_key(&self) -> (Option<SortKey>, bool) {
        if self.sort_time {
            return (Some(SortKey::Modified), true);
        }
        if self.sort_size {
            return (Some(SortKey::Size), true);
        }
        if self.sort_extension {
            return (Some(SortKey::Extension), false);
        }
        if self.sort_natural {
            return (Some(SortKey::NameNatural), false);
        }
        if self.sort_none {
            return (Some(SortKey::None), false);
        }
        if let Some(key) = self.sort {
            return (Some(key), false);
        }
        (None, false)
    }
}

#[cfg(test)]
mod tests {
    use super::Cli;
    use clap::Parser;

    #[test]
    fn sizes_are_bytes_or_1024_based_units() {
        use super::parse_size;
        assert_eq!(parse_size("500"), Ok(500));
        assert_eq!(parse_size("10k"), Ok(10 * 1024));
        assert_eq!(parse_size("1.5M"), Ok(3 * 512 * 1024));
        assert_eq!(parse_size("2GiB"), Ok(2 << 30));
        assert_eq!(parse_size("1KB"), Ok(1024));
        assert_eq!(parse_size("7B"), Ok(7));
        for bad in ["", "M", "1X", "-1", "inf", "1e3", "1.2.3"] {
            assert!(parse_size(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn times_are_ages_or_local_dates() {
        use super::parse_time_at;
        use std::time::{Duration, SystemTime};
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10_000_000);
        assert_eq!(
            parse_time_at("2d", now),
            Ok(now - Duration::from_secs(2 * 86_400))
        );
        assert_eq!(
            parse_time_at("30m", now),
            Ok(now - Duration::from_secs(1800))
        );
        assert_eq!(
            parse_time_at("1w", now),
            Ok(now - Duration::from_secs(604_800))
        );
        let day = parse_time_at("2026-11-01", now).unwrap();
        let later = parse_time_at("2026-11-01 14:30", now).unwrap();
        assert_eq!(
            later.duration_since(day).ok(),
            Some(Duration::from_secs(14 * 3600 + 1800))
        );
        for bad in ["", "2", "2x", "d", "2026-13-01", "2026-11-01T14:30", "1M"] {
            assert!(parse_time_at(bad, now).is_err(), "{bad}");
        }
        assert!(Cli::try_parse_from(["elx", "--newer", "soon"]).is_err());
    }

    #[test]
    fn repeated_flags_are_accepted_and_aa_still_counts() {
        let cli =
            Cli::try_parse_from(["elx", "-ll", "-1", "-1", "-tt", "--color", "--color=never"])
                .unwrap();
        assert!(cli.long && cli.one_per_line && cli.sort_time);
        assert_eq!(
            cli.color_overridden(),
            Some(crate::config::When::Never),
            "the last value wins"
        );
        assert!(Cli::try_parse_from(["elx", "-aa"]).unwrap().unrestricted());
        assert!(
            Cli::try_parse_from(["elx", "-a", "-a"])
                .unwrap()
                .unrestricted()
        );
        let cli = Cli::try_parse_from(["elx", "-L", "2", "-L", "3"]).unwrap();
        assert_eq!(cli.depth, Some(3));
    }

    #[test]
    fn short_h_is_not_help() {
        let cli = Cli::try_parse_from(["elx", "-lh"]).unwrap();
        assert!(cli.long && cli.human_readable);
        let err = Cli::try_parse_from(["elx", "--help"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::DisplayHelp);
    }

    #[test]
    fn last_sort_option_wins_like_ls() {
        let key = |args: &[&str]| {
            Cli::try_parse_from(std::iter::once("elx").chain(args.iter().copied()))
                .unwrap()
                .resolve_sort_key()
        };
        use super::SortKey;
        assert_eq!(key(&["-t", "-S"]), (Some(SortKey::Size), true));
        assert_eq!(key(&["-S", "-t"]), (Some(SortKey::Modified), true));
        assert_eq!(key(&["-t", "--sort", "name"]), (Some(SortKey::Name), false));
        assert_eq!(
            key(&["--sort", "size", "-X"]),
            (Some(SortKey::Extension), false)
        );
    }

    #[test]
    fn depth_must_be_positive() {
        assert!(Cli::try_parse_from(["elx", "-L", "0"]).is_err());
        assert_eq!(
            Cli::try_parse_from(["elx", "-L", "2"]).unwrap().depth,
            Some(2)
        );
    }

    #[test]
    fn sort_rejects_unknown_keys_and_accepts_snake_case() {
        assert!(Cli::try_parse_from(["elx", "--sort", "bogus"]).is_err());
        let cli = Cli::try_parse_from(["elx", "--sort", "name_natural"]).unwrap();
        assert_eq!(cli.sort, Some(super::SortKey::NameNatural));
    }

    #[test]
    fn git_ignore_mode_flag_parses_and_conflicts_with_g() {
        let cli = Cli::try_parse_from(["elx", "--git-ignore", "dim"]).unwrap();
        assert_eq!(cli.git_ignore, Some(super::GitIgnoreMode::Dim));
        assert!(Cli::try_parse_from(["elx", "-G", "--git-ignore", "hide"]).is_err());
    }

    #[test]
    fn git_ignore_can_be_disabled_with_all_supported_flags() {
        for flag in ["-G", "--nogit", "--no-git-ignore"] {
            let cli = Cli::try_parse_from(["elx", flag]).unwrap();
            assert!(
                cli.no_git_ignore,
                "flag {flag} should disable git-ignore filtering"
            );
        }
    }
}
