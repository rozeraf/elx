pub mod colors;
pub mod icons;
pub mod ls_colors;
pub mod style;

use crate::config::{Config, ThemeConfig, ThemeFile, extract_lenient};
use crate::theme::colors::Palette;
use crate::theme::icons::IconManager;
use std::path::{Path, PathBuf};

pub struct Theme {
    pub icons: IconManager,
    pub colors: Palette,
    /// Where the theme came from, for `--print-config` and `--print-theme`.
    pub source: String,
}

impl Theme {
    pub fn builtin() -> Self {
        Self {
            icons: IconManager::new(),
            colors: Palette::builtin(),
            source: "built-in".to_string(),
        }
    }

    /// Layers: built-in, then `LS_COLORS` with `[theme] ls_colors`, then the config's theme file (`[theme] file`, or `theme.toml` next to
    /// the config), then `[theme]` keys from the config. `--theme` replaces the config's file and
    /// goes last, over the config keys too; `--no-theme` keeps the built-in theme alone.
    /// Config problems are reported and skipped; `Err` is a `--theme` file that is missing.
    pub fn load(config: &ThemeConfig, flag: Option<&str>, no_theme: bool) -> Result<Self, String> {
        let mut theme = Self::builtin();
        if no_theme {
            theme.source = "built-in (--no-theme)".to_string();
            return Ok(theme);
        }
        let config_dir = Config::get_config_path().and_then(|p| p.parent().map(Path::to_path_buf));
        let config_dir = config_dir.as_deref();
        let mut problems = Vec::new();
        let from_ls_colors = config.ls_colors
            && match std::env::var("LS_COLORS") {
                Ok(value) if !value.is_empty() => {
                    ls_colors::apply(&mut theme.colors, &value);
                    true
                }
                _ => false,
            };
        if let Some(flag) = flag {
            let path = resolve(flag, Path::new(""), config_dir).filter(|p| p.is_file());
            let Some(path) = path else {
                return Err(not_found(flag, config_dir));
            };
            theme.apply_config(config, &mut problems);
            theme.apply_file(&path, &mut problems);
            theme.source = format!("{} (--theme)", path.display());
        } else {
            let file = match &config.file {
                Some(file) => {
                    let base = config_dir.unwrap_or(Path::new(""));
                    match resolve(file, base, config_dir).filter(|p| p.is_file()) {
                        Some(path) => Some((path, "theme.file")),
                        None => {
                            problems.push(format!(
                                "`theme.file`: {}; key ignored",
                                not_found(file, config_dir)
                            ));
                            None
                        }
                    }
                }
                None => config_dir
                    .map(|dir| dir.join("theme.toml"))
                    .filter(|path| path.is_file())
                    .map(|path| (path, "next to the config")),
            };
            if let Some((path, how)) = file {
                theme.apply_file(&path, &mut problems);
                theme.source = format!("{} ({how})", path.display());
            }
            theme.apply_config(config, &mut problems);
        }
        if from_ls_colors {
            theme.source = match theme.source.as_str() {
                "built-in" => "LS_COLORS".to_string(),
                source => format!("{source} over LS_COLORS"),
            };
        }
        for problem in problems {
            eprintln!(
                "elx: config: {}",
                crate::display::formatter::escape_terminal_text(&problem)
            );
        }
        Ok(theme)
    }

    fn apply_file(&mut self, path: &Path, problems: &mut Vec<String>) {
        use figment::{
            Figment,
            providers::{Format, Toml},
        };
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                problems.push(format!("{}: {error}; theme file ignored", path.display()));
                return;
            }
        };
        let (file, file_problems): (ThemeFile, _) =
            extract_lenient(Figment::from(Toml::string(&text)), "theme file ignored");
        problems.extend(
            file_problems
                .into_iter()
                .map(|p| format!("{}: {p}", path.display())),
        );
        self.colors.apply(&file.colors, "colors", problems);
        self.icons.apply(&file.icons, "icons", problems);
    }

    fn apply_config(&mut self, config: &ThemeConfig, problems: &mut Vec<String>) {
        self.colors.apply(&config.colors, "theme.colors", problems);
        self.icons.apply(&config.icons, "theme.icons", problems);
    }

    /// The whole theme as a theme file.
    pub fn to_toml(&self) -> String {
        format!("{}\n{}", self.colors.to_toml(), self.icons.to_toml())
    }
}

fn is_path(value: &str) -> bool {
    value.contains('/') || value.ends_with(".toml")
}

/// A value with a `/` or ending in `.toml` is a path (`~/` expanded, relative ones from `base`);
/// anything else is a theme name, `themes/NAME.toml` in the config directory (`None` without one).
fn resolve(value: &str, base: &Path, config_dir: Option<&Path>) -> Option<PathBuf> {
    if !is_path(value) {
        return config_dir.map(|dir| dir.join("themes").join(format!("{value}.toml")));
    }
    Some(match value.strip_prefix("~/").zip(dirs::home_dir()) {
        Some((rest, home)) => home.join(rest),
        None => base.join(value),
    })
}

fn not_found(value: &str, config_dir: Option<&Path>) -> String {
    if is_path(value) {
        return format!("theme file '{value}' not found");
    }
    let Some(config_dir) = config_dir else {
        return format!(
            "theme '{value}' not found (no config directory: neither XDG_CONFIG_HOME nor HOME is set)"
        );
    };
    let themes = config_dir.join("themes");
    let mut names: Vec<String> = std::fs::read_dir(&themes)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            name.strip_suffix(".toml").map(String::from)
        })
        .collect();
    names.sort();
    let available = if names.is_empty() {
        format!("no themes in {}", themes.display())
    } else {
        format!("available: {}", names.join(", "))
    };
    format!("theme '{value}' not found ({available})")
}

/// What an entry is, for its icon and name color. Links and special files come first, so a FIFO
/// named `log.txt` is a pipe, not a text file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Dir,
    File,
    Executable,
    Symlink,
    SymlinkDir,
    BrokenSymlink,
    Pipe,
    Socket,
    Device,
}

pub fn kind(entry: &crate::fs::entry::Entry) -> Kind {
    use std::os::unix::fs::FileTypeExt;
    // Unknown (metadata unreadable and no type from readdir): drawn as a plain file.
    let Some(file_type) = entry.file_type else {
        return Kind::File;
    };
    if file_type.is_symlink() {
        if entry.broken_link {
            Kind::BrokenSymlink
        } else if entry.links_to_dir {
            Kind::SymlinkDir
        } else {
            Kind::Symlink
        }
    } else if file_type.is_dir() {
        Kind::Dir
    } else if file_type.is_fifo() {
        Kind::Pipe
    } else if file_type.is_socket() {
        Kind::Socket
    } else if file_type.is_block_device() || file_type.is_char_device() {
        Kind::Device
    } else if entry.mode().is_some_and(|m| m & 0o111 != 0) {
        Kind::Executable
    } else {
        Kind::File
    }
}

/// `(compound, last)` extensions of a lowercase name: `x.2024.tar.gz` → `tar.gz`, `gz`.
/// A leading dot does not start an extension, so `.bashrc` has none.
pub fn extensions(name: &str) -> (Option<&str>, Option<&str>) {
    let stem = name.strip_prefix('.').unwrap_or(name);
    let mut dots = stem.rmatch_indices('.').map(|(i, _)| i);
    let last = dots
        .next()
        .map(|i| &stem[i + 1..])
        .filter(|e| !e.is_empty());
    let compound = dots
        .next()
        .map(|i| &stem[i + 1..])
        .filter(|_| last.is_some());
    (compound, last)
}

#[cfg(test)]
mod tests {
    use super::{extensions, resolve};
    use std::path::Path;

    #[test]
    fn compound_extension_is_the_last_two_segments() {
        assert_eq!(
            extensions("backup.2024.tar.gz"),
            (Some("tar.gz"), Some("gz"))
        );
        assert_eq!(extensions("main.rs"), (None, Some("rs")));
        assert_eq!(extensions(".bashrc"), (None, None));
        assert_eq!(extensions(".env.local"), (None, Some("local")));
        assert_eq!(extensions("makefile"), (None, None));
        assert_eq!(extensions("trailing."), (None, None));
    }

    #[test]
    fn theme_values_are_names_or_paths() {
        let dir = Path::new("/c");
        let config = Some(dir);
        let r = |v: &str, base: &Path| resolve(v, base, config).unwrap();
        assert_eq!(
            r("gruvbox", Path::new("/b")),
            Path::new("/c/themes/gruvbox.toml")
        );
        assert_eq!(r("theme.toml", dir), Path::new("/c/theme.toml"));
        assert_eq!(r("./x.toml", Path::new("")), Path::new("./x.toml"));
        assert_eq!(r("/abs/t", Path::new("/b")), Path::new("/abs/t"));
        assert_eq!(
            resolve("gruvbox", Path::new(""), None),
            None,
            "no name lookup without a config directory"
        );
    }
}
