use crate::display::Column;
use figment::{
    Figment,
    error::Kind,
    providers::{Env, Format, Serialized, Toml},
    value::Value,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct HyperlinkConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub files: bool,
    #[serde(default)]
    pub dirs: bool,
    #[serde(default = "default_true")]
    pub symlinks: bool,
    #[serde(default = "default_true")]
    pub executables: bool,
}

impl Default for HyperlinkConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            files: true,
            dirs: false,
            symlinks: true,
            executables: true,
        }
    }
}

/// `[hyperlinks]` inside a mode section: the same keys, each optional.
#[derive(Deserialize, Serialize, Debug, Default, Clone)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct HyperlinkOverrides {
    pub enabled: Option<bool>,
    pub files: Option<bool>,
    pub dirs: Option<bool>,
    pub symlinks: Option<bool>,
    pub executables: Option<bool>,
}

impl HyperlinkOverrides {
    pub fn apply(&self, base: &mut HyperlinkConfig) {
        base.enabled = self.enabled.unwrap_or(base.enabled);
        base.files = self.files.unwrap_or(base.files);
        base.dirs = self.dirs.unwrap_or(base.dirs);
        base.symlinks = self.symlinks.unwrap_or(base.symlinks);
        base.executables = self.executables.unwrap_or(base.executables);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
#[value(rename_all = "snake_case")]
pub enum SortKey {
    #[default]
    Name,
    NameNatural,
    Extension,
    Size,
    Modified,
    Created,
    GitStatus,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum GroupDirs {
    #[default]
    First,
    Last,
    Mixed,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct SortConfig {
    #[serde(default)]
    pub by: SortKey,

    /// Without a secondary key, ties fall back to the exact name (then the raw bytes).
    #[serde(default)]
    pub secondary_by: Option<SortKey>,

    #[serde(default = "default_true")]
    pub ignore_case: bool,

    /// Applies to the sort keys only, not to `group_dirs` or `dotfiles_first`.
    #[serde(default)]
    pub reverse: bool,

    #[serde(default)]
    pub group_dirs: GroupDirs,

    #[serde(default)]
    pub dotfiles_first: bool,
}

impl Default for SortConfig {
    fn default() -> Self {
        Self {
            by: SortKey::Name,
            secondary_by: None,
            ignore_case: true,
            reverse: false,
            group_dirs: GroupDirs::First,
            dotfiles_first: false,
        }
    }
}

/// `[sort]` inside a mode section: the same keys, each optional.
#[derive(Deserialize, Serialize, Debug, Default, Clone)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct SortOverrides {
    pub by: Option<SortKey>,
    pub secondary_by: Option<SortKey>,
    pub ignore_case: Option<bool>,
    pub reverse: Option<bool>,
    pub group_dirs: Option<GroupDirs>,
    pub dotfiles_first: Option<bool>,
}

impl SortOverrides {
    pub fn apply(&self, base: &mut SortConfig) {
        base.by = self.by.unwrap_or(base.by);
        base.secondary_by = self.secondary_by.or(base.secondary_by);
        base.ignore_case = self.ignore_case.unwrap_or(base.ignore_case);
        base.reverse = self.reverse.unwrap_or(base.reverse);
        base.group_dirs = self.group_dirs.unwrap_or(base.group_dirs);
        base.dotfiles_first = self.dotfiles_first.unwrap_or(base.dotfiles_first);
    }
}

/// `[theme]` in config.toml. A theme file holds the same tables, without `file`.
#[derive(Deserialize, Serialize, Debug, Default, Clone)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct ThemeConfig {
    /// A theme file: a path (relative to the config directory) or a name from `themes/`.
    #[serde(default)]
    pub file: Option<String>,
    /// Use `LS_COLORS` (from dircolors) as a layer between the built-in theme and the theme file.
    #[serde(default)]
    pub ls_colors: bool,
    #[serde(default)]
    pub colors: ThemeColors,
    #[serde(default)]
    pub icons: ThemeIcons,
}

#[derive(Deserialize, Serialize, Debug, Default, Clone)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct ThemeFile {
    #[serde(default)]
    pub colors: ThemeColors,
    #[serde(default)]
    pub icons: ThemeIcons,
}

/// Checked by the theme like `ThemeColors`; the flattened keys are entry kinds.
#[derive(Deserialize, Serialize, Debug, Default, Clone)]
pub struct ThemeIcons {
    #[serde(default)]
    pub names: BTreeMap<String, Value>,
    #[serde(default)]
    pub extensions: BTreeMap<String, Value>,
    #[serde(default)]
    pub dirs: BTreeMap<String, Value>,
    #[serde(flatten)]
    pub kinds: BTreeMap<String, Value>,
}

/// Values stay untyped: the theme checks each key itself, so a typo or a bad style drops only
/// that key (with a suggestion), never the whole table.
#[derive(Deserialize, Serialize, Debug, Default, Clone)]
pub struct ThemeColors {
    #[serde(default)]
    pub extensions: BTreeMap<String, Value>,
    #[serde(flatten)]
    pub roles: BTreeMap<String, Value>,
}

/// `[filter.NAME]`: patterns that `--filter NAME` adds to `--only` and `--ignore`.
#[derive(Deserialize, Serialize, Debug, Default, Clone)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct FilterProfile {
    #[serde(default)]
    pub only: Vec<String>,
    #[serde(default)]
    pub ignore: Vec<String>,
}

#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct Config {
    /// Written by v0.1.x `--init-config`; accepted and ignored so those configs keep loading.
    #[serde(default, rename = "schema_version", skip_serializing)]
    pub _schema_version: Option<u32>,
    #[serde(default)]
    pub icons: When,
    #[serde(default = "default_true")]
    pub color: bool,
    #[serde(default)]
    pub hyperlinks: HyperlinkConfig,
    /// `false`: never open a repository; no git column, nothing dimmed or hidden as gitignored.
    #[serde(default = "default_true")]
    pub git: bool,
    #[serde(default)]
    pub git_ignore: GitIgnoreMode,
    #[serde(default)]
    pub ignore: Vec<String>,
    #[serde(default = "default_collapse")]
    pub collapse: Vec<String>,
    #[serde(default = "default_true")]
    pub show_hidden_summary: bool,
    #[serde(default)]
    pub classify: bool,
    #[serde(default)]
    pub depth: Option<std::num::NonZeroUsize>,
    #[serde(default)]
    pub long: LongConfig,
    #[serde(default = "default_when_not_tty")]
    pub when_not_tty: ModeOverrides,
    #[serde(default)]
    pub sort: SortConfig,
    #[serde(default)]
    pub all: ModeOverrides,
    #[serde(default)]
    pub tree: ModeOverrides,
    #[serde(default)]
    pub filter: BTreeMap<String, FilterProfile>,
    #[serde(default)]
    pub theme: ThemeConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            _schema_version: None,
            icons: When::Auto,
            color: true,
            hyperlinks: HyperlinkConfig::default(),
            git: true,
            git_ignore: GitIgnoreMode::Dim,
            ignore: Vec::new(),
            collapse: default_collapse(),
            show_hidden_summary: true,
            classify: false,
            depth: None,
            long: LongConfig::default(),
            when_not_tty: default_when_not_tty(),
            sort: SortConfig::default(),
            all: ModeOverrides::default(),
            tree: ModeOverrides::default(),
            filter: Default::default(),
            theme: ThemeConfig::default(),
        }
    }
}

/// What to do with entries matched by `.gitignore`.
#[derive(Deserialize, Serialize, Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
#[serde(rename_all = "snake_case", from = "GitIgnoreValue")]
pub enum GitIgnoreMode {
    Hide,
    /// Show greyed out
    #[default]
    Dim,
    Show,
}

/// Also accepts the old boolean form: `true` = hide, `false` = show.
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "expected \"hide\", \"dim\", \"show\" or true/false"
)]
enum GitIgnoreValue {
    Bool(bool),
    Name(GitIgnoreName),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum GitIgnoreName {
    Hide,
    Dim,
    Show,
}

impl From<GitIgnoreValue> for GitIgnoreMode {
    fn from(value: GitIgnoreValue) -> Self {
        match value {
            GitIgnoreValue::Bool(true) | GitIgnoreValue::Name(GitIgnoreName::Hide) => Self::Hide,
            GitIgnoreValue::Name(GitIgnoreName::Dim) => Self::Dim,
            GitIgnoreValue::Bool(false) | GitIgnoreValue::Name(GitIgnoreName::Show) => Self::Show,
        }
    }
}

/// `auto`: decided from the terminal (TTY, `NO_COLOR`, `TERM=dumb`, an installed Nerd Font).
#[derive(Deserialize, Serialize, Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
#[serde(rename_all = "snake_case", from = "WhenValue")]
pub enum When {
    #[default]
    Auto,
    Always,
    Never,
}

/// Also accepts a boolean: `true` = always, `false` = never (the pre-0.4 form of `icons`).
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "expected \"auto\", \"always\", \"never\" or true/false"
)]
enum WhenValue {
    Bool(bool),
    Name(WhenName),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum WhenName {
    Auto,
    Always,
    Never,
}

impl From<WhenValue> for When {
    fn from(value: WhenValue) -> Self {
        match value {
            WhenValue::Name(WhenName::Auto) => Self::Auto,
            WhenValue::Bool(true) | WhenValue::Name(WhenName::Always) => Self::Always,
            WhenValue::Bool(false) | WhenValue::Name(WhenName::Never) => Self::Never,
        }
    }
}

#[derive(Deserialize, Serialize, Debug, Clone, Copy, PartialEq, Default, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum PermissionsFormat {
    #[default]
    Symbolic,
    Octal,
    Both,
    None,
}

#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct LongConfig {
    #[serde(default = "default_columns", deserialize_with = "non_empty_columns")]
    pub columns: Vec<Column>,
    #[serde(default = "default_true")]
    pub headers: bool,
    #[serde(default = "default_true")]
    pub autohide_columns: bool,
    #[serde(default)]
    pub permissions_format: PermissionsFormat,
    // [long] is also a mode section (active with -l). The keys repeat ModeOverrides because serde
    // cannot combine #[serde(flatten)] with deny_unknown_fields.
    pub icons: Option<When>,
    pub color: Option<bool>,
    pub classify: Option<bool>,
    pub git_ignore: Option<GitIgnoreMode>,
    pub ignore: Option<Vec<String>>,
    pub collapse: Option<Vec<String>>,
    pub one_per_line: Option<bool>,
    pub group_dirs: Option<GroupDirs>,
    pub depth: Option<std::num::NonZeroUsize>,
    #[serde(default)]
    pub hyperlinks: HyperlinkOverrides,
    #[serde(default)]
    pub sort: SortOverrides,
}

impl LongConfig {
    pub fn mode(&self) -> ModeOverrides {
        ModeOverrides {
            icons: self.icons,
            color: self.color,
            classify: self.classify,
            git_ignore: self.git_ignore,
            ignore: self.ignore.clone(),
            collapse: self.collapse.clone(),
            one_per_line: self.one_per_line,
            group_dirs: self.group_dirs,
            depth: self.depth,
            hyperlinks: self.hyperlinks.clone(),
            sort: self.sort.clone(),
        }
    }
}

impl Default for LongConfig {
    fn default() -> Self {
        Self {
            columns: default_columns(),
            headers: true,
            autohide_columns: true,
            permissions_format: PermissionsFormat::Symbolic,
            icons: None,
            color: None,
            classify: None,
            git_ignore: None,
            ignore: None,
            collapse: None,
            one_per_line: None,
            group_dirs: None,
            depth: None,
            hyperlinks: HyperlinkOverrides::default(),
            sort: SortOverrides::default(),
        }
    }
}

/// An empty list would print blank lines; it is reported and the default applies instead.
fn non_empty_columns<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Column>, D::Error> {
    let columns = Vec::<Column>::deserialize(d)?;
    if columns.is_empty() {
        return Err(serde::de::Error::custom("needs at least one column"));
    }
    Ok(columns)
}

fn default_columns() -> Vec<Column> {
    vec![
        Column::Git,
        Column::Permissions,
        Column::Links,
        Column::Owner,
        Column::Group,
        Column::Size,
        Column::Date,
        Column::Name,
    ]
}

/// Keys left unset inherit the base value. Lists (`ignore`, `collapse`) replace the base list
/// instead of extending it, so a mode can drop a pattern.
#[derive(Deserialize, Serialize, Debug, Default, Clone)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct ModeOverrides {
    pub icons: Option<When>,
    pub color: Option<bool>,
    pub classify: Option<bool>,
    pub git_ignore: Option<GitIgnoreMode>,
    pub ignore: Option<Vec<String>>,
    pub collapse: Option<Vec<String>>,
    pub one_per_line: Option<bool>,
    /// Kept since 0.2.1; `sort.group_dirs` in the same section wins over it.
    pub group_dirs: Option<GroupDirs>,
    pub depth: Option<std::num::NonZeroUsize>,
    #[serde(default)]
    pub hyperlinks: HyperlinkOverrides,
    #[serde(default)]
    pub sort: SortOverrides,
}

impl ModeOverrides {
    /// `[when_not_tty]` keys that are not set keep the non-terminal defaults, so a section that
    /// only sets one key (or an `ELX_WHEN_NOT_TTY__*` variable) does not bring colors into pipes.
    pub fn with_non_tty_defaults(&self) -> ModeOverrides {
        let defaults = default_when_not_tty();
        ModeOverrides {
            icons: self.icons.or(defaults.icons),
            color: self.color.or(defaults.color),
            one_per_line: self.one_per_line.or(defaults.one_per_line),
            ..self.clone()
        }
    }
}

fn default_when_not_tty() -> ModeOverrides {
    ModeOverrides {
        icons: Some(When::Never),
        color: Some(false),
        one_per_line: Some(true),
        ..Default::default()
    }
}

/// Dependency, build and VCS directories: huge, rarely interesting in a tree.
fn default_collapse() -> Vec<String> {
    [
        ".git",
        "node_modules",
        "target",
        ".venv",
        "venv",
        "__pycache__",
        ".mypy_cache",
        ".pytest_cache",
        ".ruff_cache",
        ".tox",
        ".gradle",
        ".next",
        ".nuxt",
        ".svelte-kit",
        ".terraform",
        ".zig-cache",
        "zig-cache",
        ".direnv",
    ]
    .map(String::from)
    .to_vec()
}

fn default_true() -> bool {
    true
}

/// Top-level config keys; environment variables are only read for these.
const TOP_LEVEL_KEYS: &[&str] = &[
    "schema_version",
    "icons",
    "color",
    "hyperlinks",
    "git",
    "git_ignore",
    "ignore",
    "collapse",
    "show_hidden_summary",
    "classify",
    "depth",
    "long",
    "when_not_tty",
    "sort",
    "all",
    "tree",
    "filter",
    "theme",
];

/// Removes the key an error points at and returns its dotted name. Only tables are descended:
/// a bad list element (`ignore.0`) removes the whole list.
fn remove_key(value: &mut Value, path: &[String]) -> Option<String> {
    let Value::Dict(_, dict) = value else {
        return None;
    };
    let (first, rest) = path.split_first()?;
    match dict.get_mut(first) {
        Some(child @ Value::Dict(..)) if !rest.is_empty() => {
            remove_key(child, rest).map(|key| format!("{first}.{key}"))
        }
        Some(_) => {
            dict.remove(first);
            Some(first.clone())
        }
        None => None,
    }
}

impl Config {
    pub fn load() -> Self {
        // ELX_LONG__HEADERS=false sets long.headers. Unrelated ELX_* variables are not ours: skip them.
        let env = Env::prefixed("ELX_").split("__").filter(|key| {
            // The filter may see the key before or after the "__" split.
            let top = key.as_str().split("__").next().unwrap_or_default();
            let top = top.split('.').next().unwrap_or_default();
            // Keys are only lowercased after this filter runs.
            TOP_LEVEL_KEYS.iter().any(|k| k.eq_ignore_ascii_case(top))
        });
        let mut figment = Figment::new();
        if let Some(path) = Self::get_config_path() {
            figment = figment.merge(Toml::file(path));
        }
        let figment = figment.merge(env);
        let (config, problems) = Self::from_figment(figment);
        for problem in problems {
            // Keys and values come from the file and the environment.
            eprintln!(
                "elx: config: {}",
                crate::display::formatter::escape_terminal_text(&problem)
            );
        }
        config
    }

    fn from_figment(figment: Figment) -> (Self, Vec<String>) {
        extract_lenient(figment, "using built-in defaults")
    }

    /// `None` when there is no config directory (no `XDG_CONFIG_HOME`, no `HOME`, no passwd
    /// entry): then there is no config file, rather than a `config.toml` in whatever directory
    /// elx runs in.
    pub fn get_config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("elx").join("config.toml"))
    }

    pub fn get_default_config_template() -> String {
        format!(
            "{TEMPLATE}{}{}",
            crate::theme::colors::template_section(),
            crate::theme::icons::template_section()
        )
    }
}

/// A bad or unknown key (a typo, or a key from a newer elx) is reported and dropped; the rest
/// still applies. Only an unparsable file falls back to the defaults, with `fallback` said.
pub fn extract_lenient<T: DeserializeOwned + Default>(
    figment: Figment,
    fallback: &str,
) -> (T, Vec<String>) {
    let mut problems = Vec::new();
    let mut value: Value = match figment.extract() {
        Ok(value) => value,
        Err(error) => {
            problems.push(format!("{error}; {fallback}"));
            return (T::default(), problems);
        }
    };
    // Each pass removes at least one key, so this terminates; the bound is only a safety net.
    for _ in 0..256 {
        let errors = match Figment::from(Serialized::defaults(&value)).extract::<T>() {
            Ok(config) => return (config, problems),
            Err(errors) => errors,
        };
        let mut removed = false;
        for error in errors {
            let Some(key) = remove_key(&mut value, &error.path) else {
                problems.push(format!("{error}"));
                continue;
            };
            removed = true;
            problems.push(match &error.kind {
                Kind::UnknownField(..) => format!("unknown key `{key}` ignored"),
                kind => format!("`{key}`: {kind}; key ignored"),
            });
        }
        if !removed {
            break;
        }
    }
    problems.push(fallback.to_string());
    (T::default(), problems)
}

const TEMPLATE: &str = r#"# elx configuration file

# Icons next to file names: "auto" (when a Nerd Font is installed), "always" or "never"
icons = "auto"

# Use colors in output
color = true

# Git status (the git column, dimmed/hidden gitignored entries, --changed). It is computed only
# when something shows it; false turns it off entirely, like --no-git.
git = true

# Entries matched by .gitignore: "hide", "dim" (shown greyed out) or "show"
git_ignore = "dim"

# Global ignore patterns (gitignore syntax; "!pattern" re-includes, the last match wins)
# Example: ignore = ["*.json", "node_modules", "bin"]
ignore = []

# Append indicators like ls -F: / directory, @ symlink, * executable, | FIFO, = socket
classify = false

# Directories shown in tree view without descending into them (gitignore-style patterns).
# Setting this replaces the default list; collapse = [] expands everything.
collapse = [
    ".git",
    "node_modules",
    "target",
    ".venv",
    "venv",
    "__pycache__",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".tox",
    ".gradle",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".terraform",
    ".zig-cache",
    "zig-cache",
    ".direnv",
]

# Print how many entries were hidden and why below the listing
# (on stderr when the output is piped; never when neither stdout nor stderr is a terminal)
show_hidden_summary = true

# Default recursion depth for tree view (uncomment to set)
# depth = 3

[hyperlinks]
# Master switch: enable clickable OSC 8 hyperlinks in supported terminals
enabled = true
# Control which entry types get hyperlinks
files = true
dirs = false        # disabled: clicking a dir opens it in a file manager
symlinks = true
executables = true

[long]
# Display column headers in long listing format
headers = true

# Automatically hide columns that are empty for all shown entries (e.g., Git column if no changes)
autohide_columns = true

# [long] is also a mode section for -l and accepts the per-mode keys listed below, e.g.
# group_dirs = "mixed"

# Permissions display format: symbolic (drwxr-sr-x), octal (4755), both (drwxr-sr-x 4755), none
permissions_format = "symbolic"

# Columns to display in long listing format.
# Available columns: git, permissions, links, owner, group, size, date, name
columns = [
    "git",
    "permissions",
    "links",
    "owner",
    "group",
    "size",
    "date",
    "name",
]

[sort]
# Primary sort key:
#   name, name_natural, extension, size, modified, created, git_status, none
by = "name"

# Tiebreaker when primary values are equal (same keys available, or omit)
# secondary_by = "name"

# Case-insensitive comparison for name/extension keys (by Unicode code point, not the locale)
ignore_case = true

# Reverse sort order (applies to sort keys, not to dir/dotfile grouping)
reverse = false

# Directory grouping: first, last, mixed
group_dirs = "first"

# Show dotfiles (names starting with .) before regular entries in their group
dotfiles_first = false

# Named filter profiles for --filter NAME (several: --filter rust,docs).
# only: added to --only; ignore: added to --ignore (kept with -u and --no-config-ignore).
# [filter.rust]
# only = ["*.rs", "Cargo.toml", "Cargo.lock"]
# ignore = ["target/"]

# Per-mode overrides: keys set here replace the values above while the mode is active.
# Applied in order: [long] (-l), [all] (-a, -A, -u), [tree] (-T, -L), [when_not_tty] (output is not
# a terminal),
# then CLI flags.
# Supported keys: icons, color, classify, git_ignore, ignore, collapse, one_per_line, group_dirs,
# depth, plus the [hyperlinks] and [sort] keys as subtables ([tree.sort], [long.hyperlinks]).
# Lists (ignore, collapse) replace the global list.
[all]
# classify = true

[tree]
# git_ignore = "dim"
# collapse = ["target", "node_modules", ".git"]
# group_dirs = "first"
# depth = 3

# [tree.sort]
# by = "name"

[when_not_tty]
# Output redirected to a file or pipe. Hyperlinks are always disabled here.
icons = "never"
color = false
one_per_line = true
"#;

#[cfg(test)]
mod tests {
    use super::{Config, GitIgnoreMode};
    use figment::{
        Figment,
        providers::{Format, Toml},
        value::Value,
    };

    fn parse(toml: &str) -> Config {
        Figment::from(Toml::string(toml)).extract().unwrap()
    }

    #[test]
    fn git_ignore_accepts_modes_and_old_booleans() {
        for (value, mode) in [
            ("\"hide\"", GitIgnoreMode::Hide),
            ("\"dim\"", GitIgnoreMode::Dim),
            ("\"show\"", GitIgnoreMode::Show),
            ("true", GitIgnoreMode::Hide),
            ("false", GitIgnoreMode::Show),
        ] {
            assert_eq!(parse(&format!("git_ignore = {value}")).git_ignore, mode);
        }
        assert_eq!(
            parse("[tree]\ngit_ignore = \"dim\"").tree.git_ignore,
            Some(GitIgnoreMode::Dim)
        );
    }

    #[test]
    fn v0_1_configs_with_schema_version_still_load() {
        let config = parse("schema_version = 3\nicons = false\n");
        assert_eq!(config.icons, super::When::Never);
    }

    #[test]
    fn depth_zero_is_rejected() {
        let result: Result<Config, _> = Figment::from(Toml::string("depth = 0")).extract();
        assert!(result.is_err());
        assert_eq!(parse("depth = 2").depth.map(|d| d.get()), Some(2));
    }

    fn load(toml: &str) -> (Config, Vec<String>) {
        Config::from_figment(Figment::from(Toml::string(toml)))
    }

    #[test]
    fn bad_and_unknown_keys_are_dropped_and_the_rest_applies() {
        let (config, problems) = load(
            "icons = false\nicns = true\ndepth = 0\n[long]\nheaders = \"no\"\nfuture = 1\n[tree]\ngit_ignore = \"dim\"\n",
        );
        assert_eq!(config.icons, super::When::Never);
        assert!(config.depth.is_none());
        assert!(config.long.headers, "bad value falls back to the default");
        assert_eq!(config.tree.git_ignore, Some(GitIgnoreMode::Dim));
        let text = problems.join("\n");
        for key in ["icns", "depth", "long.headers", "long.future"] {
            assert!(
                text.contains(&format!("`{key}`")),
                "{key} missing in {text}"
            );
        }
        assert!(!text.contains("built-in defaults"), "{text}");
    }

    #[test]
    fn a_bad_list_element_drops_only_that_list() {
        let (config, problems) =
            load("classify = true\nignore = [1, \"a\"]\n[long]\ncolumns = [\"git\", \"bogus\"]\n");
        assert!(config.classify);
        assert!(config.ignore.is_empty());
        assert_eq!(config.long.columns, super::LongConfig::default().columns);
        let text = problems.join("\n");
        assert!(
            text.contains("`ignore`") && text.contains("`long.columns`"),
            "{text}"
        );
        assert!(!text.contains("built-in defaults"), "{text}");
    }

    #[test]
    fn config_errors_do_not_name_rust_types() {
        let (_, problems) = load("icons = \"sometimes\"\ngit_ignore = 3\nlong = 5\n");
        assert_eq!(problems.len(), 3, "{problems:?}");
        for problem in &problems {
            assert!(
                !problem.contains("enum") && !problem.contains("struct"),
                "{problem}"
            );
        }
    }

    #[test]
    fn an_empty_column_list_falls_back_to_the_default() {
        let (config, problems) = load("[long]\ncolumns = []\nheaders = false\n");
        assert_eq!(config.long.columns, super::LongConfig::default().columns);
        assert!(!config.long.headers);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("`long.columns`") && problems[0].contains("at least one column"),
            "{problems:?}"
        );
    }

    #[test]
    fn unparsable_file_falls_back_to_defaults() {
        let (config, problems) = load("icons = \n");
        assert_eq!(config.icons, super::When::Auto);
        assert!(problems[0].contains("built-in defaults"), "{problems:?}");
    }

    #[test]
    fn top_level_keys_match_the_config_struct() {
        let Value::Dict(_, dict) = Value::serialize(Config::default()).unwrap() else {
            panic!("config is not a table");
        };
        for key in dict.keys() {
            assert!(super::TOP_LEVEL_KEYS.contains(&key.as_str()), "{key}");
        }
    }

    #[test]
    fn defaults_dim_ignored_entries_and_collapse_dependency_dirs() {
        let config = parse("");
        assert_eq!(config.git_ignore, GitIgnoreMode::Dim);
        assert!(config.collapse.iter().any(|c| c == "node_modules"));
        let template = parse(&Config::get_default_config_template());
        assert_eq!(template.collapse, config.collapse);
        assert_eq!(template.git_ignore, config.git_ignore);
    }

    #[test]
    fn mode_sections_accept_depth_hyperlinks_and_sort() {
        let (config, problems) = load(
            "[tree]\ndepth = 2\n[tree.sort]\nby = \"size\"\nreverse = true\n[long.hyperlinks]\nenabled = false\n[all.sort]\nbogus = 1\n",
        );
        assert_eq!(config.tree.depth.map(|d| d.get()), Some(2));
        assert_eq!(config.tree.sort.by, Some(super::SortKey::Size));
        assert_eq!(config.tree.sort.reverse, Some(true));
        assert!(config.tree.sort.group_dirs.is_none());
        assert_eq!(config.long.mode().hyperlinks.enabled, Some(false));
        assert_eq!(problems, ["unknown key `all.sort.bogus` ignored"]);
    }

    #[test]
    fn filter_profiles_load() {
        let (config, problems) = load(
            "[filter.rust]\nonly = [\"*.rs\"]\n[filter.docs]\nignore = [\"*.tmp\"]\nbogus = 1\n",
        );
        assert_eq!(config.filter["rust"].only, ["*.rs"]);
        assert!(config.filter["rust"].ignore.is_empty());
        assert_eq!(config.filter["docs"].ignore, ["*.tmp"]);
        assert_eq!(problems, ["unknown key `filter.docs.bogus` ignored"]);
    }

    #[test]
    fn default_template_parses() {
        parse(&Config::get_default_config_template());
    }
}
