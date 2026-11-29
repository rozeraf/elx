use super::style::{Painted, parse_style, style_text};
use super::{Kind, kind};
use crate::config::ThemeColors;
use crate::fs::entry::Entry;
use crossterm::style::ContentStyle;
use figment::value::Value;
use std::collections::BTreeMap;

/// What a piece of output is; each role has its own style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    File,
    Dir,
    Symlink,
    Executable,
    SymlinkDir,
    BrokenSymlink,
    Pipe,
    Socket,
    Device,
    SymlinkTarget,
    NameIgnored,
    Size,
    Date,
    Owner,
    Group,
    Header,
    PermTypeDir,
    PermTypeFile,
    PermTypeOther,
    PermRead,
    PermWrite,
    PermExec,
    PermSetuid,
    PermSetuidNoexec,
    PermSticky,
    PermStickyNoexec,
    PermNone,
    PermOctal,
    GitConflict,
    GitModified,
    GitAdded,
    GitDeleted,
    GitUntracked,
    GitIgnored,
    Collapsed,
    Summary,
}

/// Every role with its config key and built-in style, in `Role` order. The single source for
/// the built-in palette, config keys and the template.
pub const ROLES: &[(Role, &str, &str)] = &[
    (Role::File, "file", "normal"),
    (Role::Dir, "dir", "bold brightblue"),
    (Role::Symlink, "symlink", "brightcyan"),
    (Role::Executable, "executable", "bold brightgreen"),
    (Role::SymlinkDir, "symlink_dir", "brightcyan"),
    (Role::BrokenSymlink, "broken_symlink", "brightred"),
    (Role::Pipe, "pipe", "yellow"),
    (Role::Socket, "socket", "bold magenta"),
    (Role::Device, "device", "bold yellow"),
    (Role::SymlinkTarget, "symlink_target", "brightcyan"),
    (Role::NameIgnored, "name_ignored", "dim"),
    (Role::Size, "size", "brightgreen"),
    (Role::Date, "date", "brightcyan"),
    (Role::Owner, "owner", "brightyellow"),
    (Role::Group, "group", "brightyellow"),
    (Role::Header, "header", "ul"),
    (Role::PermTypeDir, "perm_type_dir", "brightblue"),
    (Role::PermTypeFile, "perm_type_file", "white"),
    (Role::PermTypeOther, "perm_type_other", "brightcyan"),
    (Role::PermRead, "perm_read", "brightyellow"),
    (Role::PermWrite, "perm_write", "brightred"),
    (Role::PermExec, "perm_exec", "brightgreen"),
    (Role::PermSetuid, "perm_setuid", "brightmagenta"),
    (Role::PermSetuidNoexec, "perm_setuid_noexec", "magenta"),
    (Role::PermSticky, "perm_sticky", "brightcyan"),
    (Role::PermStickyNoexec, "perm_sticky_noexec", "cyan"),
    (Role::PermNone, "perm_none", "white"),
    (Role::PermOctal, "perm_octal", "brightyellow"),
    (Role::GitConflict, "git_conflict", "brightred"),
    (Role::GitModified, "git_modified", "brightyellow"),
    (Role::GitAdded, "git_added", "brightgreen"),
    (Role::GitDeleted, "git_deleted", "brightred"),
    (Role::GitUntracked, "git_untracked", "brightblue"),
    (Role::GitIgnored, "git_ignored", "white"),
    (Role::Collapsed, "collapsed", "brightblack"),
    (Role::Summary, "summary", "brightblack"),
];

pub struct Palette {
    styles: Vec<ContentStyle>,
    /// The style text behind each role, for `--print-theme`.
    texts: Vec<String>,
    /// Lowercase extension → (style text, style).
    extensions: BTreeMap<String, (String, ContentStyle)>,
}

impl Palette {
    pub fn builtin() -> Self {
        Self {
            styles: ROLES
                .iter()
                // Built-in styles are tested to parse; a failure here is a bug in ROLES.
                .map(|(_, _, style)| parse_style(style).unwrap_or_default())
                .collect(),
            texts: ROLES
                .iter()
                .map(|(_, _, style)| style.to_string())
                .collect(),
            extensions: BTreeMap::new(),
        }
    }

    /// Applies `[colors]` from a config or theme file; `prefix` names the table in messages.
    /// A replaced style replaces the role's style as a whole.
    pub fn apply(&mut self, colors: &ThemeColors, prefix: &str, problems: &mut Vec<String>) {
        for (key, value) in &colors.roles {
            let Some(index) = ROLES.iter().position(|(_, k, _)| k == key) else {
                let hint = closest(key, ROLES.iter().map(|(_, k, _)| *k))
                    .map(|k| format!(" (did you mean `{k}`?)"))
                    .unwrap_or_default();
                problems.push(format!("unknown key `{prefix}.{key}` ignored{hint}"));
                continue;
            };
            if let Some((text, style)) = parse_value(&format!("{prefix}.{key}"), value, problems) {
                self.styles[index] = style;
                self.texts[index] = text;
            }
        }
        for (extension, value) in &colors.extensions {
            let key = format!("{prefix}.extensions.{extension}");
            if let Some(parsed) = parse_value(&key, value, problems) {
                let extension = extension.trim_start_matches('.').to_lowercase();
                self.extensions.insert(extension, parsed);
            }
        }
    }

    pub fn set(&mut self, role: Role, style: ContentStyle) {
        self.styles[role as usize] = style;
        self.texts[role as usize] = style_text(style);
    }

    pub fn set_extension(&mut self, extension: &str, style: ContentStyle) {
        self.extensions
            .insert(extension.to_lowercase(), (style_text(style), style));
    }

    pub fn style(&self, role: Role) -> ContentStyle {
        self.styles[role as usize]
    }

    pub fn paint<D: std::fmt::Display>(&self, role: Role, content: D) -> Painted<D> {
        Painted {
            style: self.style(role),
            content,
        }
    }

    /// Kind first (links, directories, special files, executables), then the extension, so an
    /// executable `build.sh` keeps the executable style, like GNU ls.
    pub fn name_style(&self, entry: &Entry) -> ContentStyle {
        let role = match kind(entry) {
            Kind::Dir => Role::Dir,
            Kind::File => Role::File,
            Kind::Executable => Role::Executable,
            Kind::Symlink => Role::Symlink,
            Kind::SymlinkDir => Role::SymlinkDir,
            Kind::BrokenSymlink => Role::BrokenSymlink,
            Kind::Pipe => Role::Pipe,
            Kind::Socket => Role::Socket,
            Kind::Device => Role::Device,
        };
        if role == Role::File && !self.extensions.is_empty() {
            let name = entry.name.to_lowercase();
            let (compound, last) = super::extensions(&name);
            if let Some((_, style)) = [compound, last]
                .into_iter()
                .flatten()
                .find_map(|e| self.extensions.get(e))
            {
                return *style;
            }
        }
        self.style(role)
    }

    /// The palette as the `[colors]` tables of a theme file.
    pub fn to_toml(&self) -> String {
        let mut out = String::from("[colors]\n");
        for ((_, key, _), text) in ROLES.iter().zip(&self.texts) {
            out.push_str(&format!("{key} = {}\n", super::icons::toml_string(text)));
        }
        out.push_str("\n[colors.extensions]\n");
        for (extension, (text, _)) in &self.extensions {
            out.push_str(&format!(
                "{} = {}\n",
                toml_key(extension),
                super::icons::toml_string(text)
            ));
        }
        out
    }
}

/// The `[theme]` part of the `--init-config` template, with every role at its built-in style.
pub fn template_section() -> String {
    let mut out = String::from(
        r#"
# Colors and icons. ~/.config/elx/theme.toml is used when it exists; "file" picks
# another theme file: a path (relative to this directory) or a name from
# ~/.config/elx/themes/. --theme NAME|PATH wins over all of this, --no-theme uses the
# built-in theme. A theme file holds the same tables without the "theme." prefix
# ([colors], [colors.extensions], [icons], [icons.names], ...); `elx --print-theme` prints
# the theme in effect that way.
# Keys set here apply on top of the theme file.
#
# Styles use git's color syntax: up to two colors (foreground, then background) out of
# normal, default, black, red, green, yellow, blue, magenta, cyan, white, their bright forms
# (brightblue), 0-255 or #rrggbb; plus bold, dim, italic, ul, blink, reverse, strike
# (no-bold etc. turn one off). A style replaces the built-in one as a whole, except
# name_ignored (gitignored names in the "dim" git_ignore mode), laid over the name's style:
# its colors replace, its attributes add, no-bold removes bold.
[theme]
# file = "theme.toml"
# Take colors from LS_COLORS (dircolors) under the theme file: di ln or ex pi so bd cd fi and
# *.ext patterns; the other keys have no counterpart in elx.
# ls_colors = false

[theme.colors]
"#,
    );
    for (_, key, style) in ROLES {
        out.push_str(&format!("# {key} = \"{style}\"\n"));
    }
    out.push_str(
        r#"
# Regular files by extension ("md", or "tar.gz" for the last two); executables, directories
# and links keep their own style.
[theme.colors.extensions]
# md = "yellow"
"#,
    );
    out
}

fn toml_key(key: &str) -> String {
    format!("\"{}\"", key.replace('\\', "\\\\").replace('"', "\\\""))
}

fn parse_value(
    key: &str,
    value: &Value,
    problems: &mut Vec<String>,
) -> Option<(String, ContentStyle)> {
    let text = match value {
        Value::String(_, text) => text.clone(),
        // `208` unquoted in TOML, or ELX_THEME__COLORS__SIZE=208, arrives as a number.
        Value::Num(_, n) => match n.to_u128_lossy() {
            Some(n) => n.to_string(),
            None => {
                problems.push(format!("`{key}`: expected a style string; key ignored"));
                return None;
            }
        },
        _ => {
            problems.push(format!("`{key}`: expected a style string; key ignored"));
            return None;
        }
    };
    match parse_style(&text) {
        Ok(style) => Some((text, style)),
        Err(error) => {
            problems.push(format!("`{key}`: {error}; key ignored"));
            None
        }
    }
}

/// The candidate within two edits of `key`, for "did you mean" hints.
pub(crate) fn closest<'a>(key: &str, candidates: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    candidates
        .map(|c| (edit_distance(key, c), c))
        .filter(|(d, _)| *d <= 2)
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| c)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let substitute = previous + usize::from(ca != *cb);
            previous = row[j + 1];
            row[j + 1] = substitute.min(row[j] + 1).min(previous + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::{Palette, ROLES, Role};
    use crate::theme::style::parse_style;

    #[test]
    fn roles_are_in_enum_order_with_unique_keys_and_valid_styles() {
        for (i, (role, key, style)) in ROLES.iter().enumerate() {
            assert_eq!(*role as usize, i, "{key}");
            assert!(parse_style(style).is_ok(), "{key}: {style}");
            assert_eq!(
                ROLES.iter().filter(|(_, k, _)| k == key).count(),
                1,
                "{key}"
            );
        }
        assert_eq!(Palette::builtin().styles.len(), ROLES.len());
    }

    fn colors(toml: &str) -> crate::config::ThemeColors {
        use figment::{
            Figment,
            providers::{Format, Toml},
        };
        let file: crate::config::ThemeFile = Figment::from(Toml::string(toml)).extract().unwrap();
        file.colors
    }

    #[test]
    fn overrides_replace_roles_and_report_bad_keys_one_by_one() {
        let mut palette = Palette::builtin();
        let mut problems = Vec::new();
        palette.apply(
            &colors("[colors]\ndir = \"bold\"\nsize = 208\ndri = \"red\"\ndate = \"blu\"\nowner = true\n[colors.extensions]\nmd = \"yellow\"\n\".TXT\" = \"red\"\nrs = \"x\"\n"),
            "colors",
            &mut problems,
        );
        assert_eq!(palette.texts[Role::Dir as usize], "bold");
        assert_eq!(palette.texts[Role::Size as usize], "208");
        assert_eq!(palette.texts[Role::Date as usize], "brightcyan");
        assert!(palette.extensions.contains_key("md") && palette.extensions.contains_key("txt"));
        assert_eq!(problems.len(), 4, "{problems:?}");
        assert!(
            problems
                .contains(&"unknown key `colors.dri` ignored (did you mean `dir`?)".to_string())
        );
        assert!(
            problems
                .iter()
                .any(|p| p.starts_with("`colors.date`: unknown color"))
        );
        assert!(
            problems
                .iter()
                .any(|p| p.starts_with("`colors.owner`: expected a style"))
        );
        assert!(
            problems
                .iter()
                .any(|p| p.starts_with("`colors.extensions.rs`:"))
        );
    }

    #[test]
    fn printed_theme_and_template_round_trip_to_the_builtin_palette() {
        let builtin = Palette::builtin();
        let mut reloaded = Palette::builtin();
        let mut problems = Vec::new();
        reloaded.apply(&colors(&builtin.to_toml()), "colors", &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(reloaded.texts, builtin.texts);
        assert_eq!(reloaded.styles, builtin.styles);
        let uncommented: String = super::template_section()
            .lines()
            .map(|l| {
                l.strip_prefix("# ")
                    .filter(|l| l.contains(" = \""))
                    .unwrap_or(l)
            })
            .map(|l| format!("{l}\n"))
            .collect();
        let config: crate::config::Config = figment::Figment::from(
            <figment::providers::Toml as figment::providers::Format>::string(&uncommented),
        )
        .extract()
        .unwrap();
        let mut from_template = Palette::builtin();
        from_template.apply(&config.theme.colors, "theme.colors", &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(from_template.texts, builtin.texts);
    }

    #[test]
    fn printed_styles_stay_valid_toml() {
        let mut palette = Palette::builtin();
        palette.apply(
            &colors("[colors]\ndir = \"bold\\nred\"\n"),
            "colors",
            &mut Vec::new(),
        );
        let mut reloaded = Palette::builtin();
        let mut problems = Vec::new();
        reloaded.apply(&colors(&palette.to_toml()), "colors", &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(reloaded.style(Role::Dir), palette.style(Role::Dir));
    }

    #[test]
    fn extension_styles_apply_to_regular_files_only() {
        let mut palette = Palette::builtin();
        palette.apply(
            &colors("[colors.extensions]\nsh = \"red\"\n\"tar.gz\" = \"blue\"\ngz = \"green\"\n"),
            "colors",
            &mut Vec::new(),
        );
        let dir = std::env::temp_dir().join(format!("elx-ext-style-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, mode: u32| {
            use std::os::unix::fs::PermissionsExt;
            let path = dir.join(name);
            std::fs::write(&path, "").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            crate::fs::entry::Entry::from_path(path).unwrap()
        };
        let style = |s: &str| crate::theme::style::parse_style(s).unwrap();
        assert_eq!(palette.name_style(&file("a.sh", 0o644)), style("red"));
        assert_eq!(
            palette.name_style(&file("b.sh", 0o755)),
            style("bold brightgreen")
        );
        assert_eq!(
            palette.name_style(&file("x.2024.TAR.GZ", 0o644)),
            style("blue")
        );
        assert_eq!(palette.name_style(&file("x.gz", 0o644)), style("green"));
        assert_eq!(palette.name_style(&file("README", 0o644)), style("normal"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
