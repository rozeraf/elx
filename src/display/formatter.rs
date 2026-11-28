use crate::config::GitIgnoreMode;
use crate::display::DisplayOptions;
use crate::fs::entry::Entry;
use crate::git::GitStatus;
use crate::theme::Theme;
use chrono::{DateTime, Local};
use crossterm::style::{Color, Stylize};
use serde::{Deserialize, Serialize};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use unicode_width::UnicodeWidthStr;
use uzers::{Groups, Users, UsersCache};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    Permissions,
    Links,
    Owner,
    Group,
    Size,
    Date,
    Name,
    Git,
}

/// Escape terminal controls and bidirectional formatting without changing filesystem paths.
pub fn escape_terminal_text(text: &str) -> String {
    let mut escaped = String::new();
    for ch in text.chars() {
        if ch.is_control()
            || matches!(ch, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        {
            escaped.extend(ch.escape_default());
        } else if ch == '\\' {
            escaped.push_str("\\\\");
        } else {
            escaped.push(ch);
        }
    }
    escaped
}

pub fn wrap_hyperlink(uri: &str, text: &str) -> String {
    format!("\x1b]8;;{}\x1b\\{}\x1b]8;;\x1b\\", uri, text)
}

pub fn file_uri(path: &Path) -> String {
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes()
    };
    #[cfg(not(unix))]
    let bytes = path.to_string_lossy().as_bytes();

    let mut uri = String::from("file://");
    for byte in bytes {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(*byte as char);
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

pub(crate) fn colored_name(
    theme: &Theme,
    options: &DisplayOptions,
    entry: &Entry,
    safe_name: &str,
) -> String {
    if !options.color {
        safe_name.to_string()
    } else if options.git_ignore == GitIgnoreMode::Dim
        && entry.git_status == Some(GitStatus::Ignored)
    {
        safe_name.with(Color::DarkGrey).to_string()
    } else {
        theme
            .colors
            .colorize(safe_name, &entry.metadata)
            .to_string()
    }
}

/// `ls -F` indicators. Symlinks shown with their `-> target` get none, like `ls -lF`.
pub(crate) fn classify_suffix(entry: &Entry) -> &'static str {
    use std::os::unix::fs::FileTypeExt;
    let ft = entry.metadata.file_type();
    if ft.is_dir() {
        "/"
    } else if ft.is_symlink() {
        "@"
    } else if ft.is_fifo() {
        "|"
    } else if ft.is_socket() {
        "="
    } else if ft.is_file() && entry.metadata.mode() & 0o111 != 0 {
        "*"
    } else {
        ""
    }
}

pub(crate) fn should_hyperlink(options: &DisplayOptions, entry: &Entry) -> bool {
    if !options.hyperlinks.enabled {
        return false;
    }
    let ft = entry.metadata.file_type();
    if ft.is_dir() {
        return options.hyperlinks.dirs;
    }
    if ft.is_symlink() {
        return options.hyperlinks.symlinks;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if entry.metadata.mode() & 0o111 != 0 {
            return options.hyperlinks.executables;
        }
    }
    options.hyperlinks.files
}

pub struct Cell {
    pub content: String,
    pub width: usize,
}

pub struct ColumnFormatter<'a> {
    pub theme: &'a Theme,
    pub options: &'a DisplayOptions,
    /// passwd/group lookups are slow (NSS, maybe LDAP) and repeat for every file.
    users: UsersCache,
}

impl<'a> ColumnFormatter<'a> {
    pub fn new(theme: &'a Theme, options: &'a DisplayOptions) -> Self {
        Self {
            theme,
            options,
            users: UsersCache::new(),
        }
    }

    pub fn format_column(&self, col: Column, entry: &Entry) -> Cell {
        let metadata = &entry.metadata;

        match col {
            Column::Permissions => {
                use crate::config::PermissionsFormat;

                let (content, width) = match self.options.permissions_format {
                    PermissionsFormat::Symbolic => {
                        let c = if self.options.color {
                            format_permissions_colored(metadata.mode())
                        } else {
                            format_permissions(metadata.mode())
                        };
                        (c, 10usize)
                    }
                    PermissionsFormat::Octal => {
                        let oct = format_permissions_octal(metadata.mode());
                        let c = if self.options.color {
                            oct.with(Color::Yellow).to_string()
                        } else {
                            oct
                        };
                        (c, 4usize)
                    }
                    PermissionsFormat::Both => {
                        let sym = if self.options.color {
                            format_permissions_colored(metadata.mode())
                        } else {
                            format_permissions(metadata.mode())
                        };
                        let oct = format_permissions_octal(metadata.mode());
                        let c = if self.options.color {
                            format!("{} {}", sym, oct.with(Color::Yellow))
                        } else {
                            format!("{} {}", sym, oct)
                        };
                        (c, 15usize)
                    }
                    PermissionsFormat::None => (String::new(), 0usize),
                };
                Cell { content, width }
            }
            Column::Links => {
                #[cfg(unix)]
                let nlink = {
                    use std::os::unix::fs::MetadataExt;
                    metadata.nlink()
                };
                #[cfg(not(unix))]
                let nlink = 1;

                let content = nlink.to_string();
                let width = content.len();
                Cell { content, width }
            }
            Column::Owner => {
                #[cfg(unix)]
                let uid = {
                    use std::os::unix::fs::MetadataExt;
                    metadata.uid()
                };
                #[cfg(not(unix))]
                let uid = 0;

                let owner_name = self
                    .users
                    .get_user_by_uid(uid)
                    .map(|u| u.name().to_string_lossy().into_owned())
                    .unwrap_or_else(|| uid.to_string());

                let width = owner_name.len();
                let content = if !self.options.color {
                    owner_name
                } else {
                    owner_name.with(Color::Yellow).to_string()
                };
                Cell { content, width }
            }
            Column::Group => {
                #[cfg(unix)]
                let gid = {
                    use std::os::unix::fs::MetadataExt;
                    metadata.gid()
                };
                #[cfg(not(unix))]
                let gid = 0;

                let group_name = self
                    .users
                    .get_group_by_gid(gid)
                    .map(|g| g.name().to_string_lossy().into_owned())
                    .unwrap_or_else(|| gid.to_string());

                let width = group_name.len();
                let content = if !self.options.color {
                    group_name
                } else {
                    group_name.with(Color::Yellow).to_string()
                };
                Cell { content, width }
            }
            Column::Size => {
                let size_text = format_size(metadata.len());
                let width = size_text.len();
                let content = if !self.options.color {
                    size_text
                } else {
                    size_text.with(Color::Green).to_string()
                };
                Cell { content, width }
            }
            Column::Date => {
                let modified: DateTime<Local> = metadata
                    .modified()
                    .map(|t| t.into())
                    .unwrap_or_else(|_| Local::now());
                let date_str = format_date(modified, Local::now());
                let width = date_str.len();
                let content = if !self.options.color {
                    date_str
                } else {
                    date_str.with(Color::Cyan).to_string()
                };
                Cell { content, width }
            }
            Column::Git => {
                let (symbol, color) = match entry.git_status {
                    Some(GitStatus::Conflict) => ("U", Color::Red),
                    Some(GitStatus::Modified) => ("M", Color::Yellow),
                    Some(GitStatus::Added) => ("A", Color::Green),
                    Some(GitStatus::Deleted) => ("D", Color::Red),
                    Some(GitStatus::Untracked) => ("?", Color::Blue),
                    Some(GitStatus::Ignored) => ("!", Color::Grey),
                    _ => (" ", Color::Reset),
                };

                let content = if self.options.color && color != Color::Reset {
                    symbol.with(color).to_string()
                } else {
                    symbol.to_string()
                };
                Cell { content, width: 1 }
            }
            Column::Name => {
                let icon_str = if !self.options.icons {
                    "".to_string()
                } else {
                    self.theme
                        .icons
                        .get_icon(&entry.path, entry.metadata.is_dir())
                };

                let icon_width = if icon_str.is_empty() {
                    0
                } else {
                    icon_str.width() + 1
                };
                let icon = if icon_str.is_empty() {
                    "".to_string()
                } else {
                    format!("{} ", icon_str)
                };

                let safe_name = escape_terminal_text(&entry.name);
                let name = colored_name(self.theme, self.options, entry, &safe_name);

                let suffix = if self.options.classify && entry.link_target.is_none() {
                    classify_suffix(entry)
                } else {
                    ""
                };
                let suffix_width = suffix.len();

                let target = if let Some(t) = &entry.link_target {
                    let target_name = escape_terminal_text(&t.to_string_lossy());
                    if !self.options.color {
                        format!(" -> {}", target_name)
                    } else {
                        format!(" -> {}", target_name.with(Color::Cyan))
                    }
                } else {
                    "".to_string()
                };

                let target_width = if let Some(t) = &entry.link_target {
                    escape_terminal_text(&t.to_string_lossy()).width() + 4
                } else {
                    0
                };

                let content = format!("{}{}{}{}", icon, name, suffix, target);

                let content = if should_hyperlink(self.options, entry) {
                    let uri = file_uri(&entry.abs_path);
                    wrap_hyperlink(&uri, &content)
                } else {
                    content
                };

                Cell {
                    content,
                    width: icon_width + safe_name.width() + suffix_width + target_width,
                }
            }
        }
    }
}

fn format_permissions(mode: u32) -> String {
    let mut s = String::with_capacity(10);
    s.push(match mode & 0o170000 {
        0o040000 => 'd',
        0o100000 => '-',
        0o120000 => 'l',
        0o010000 => 'p',
        0o140000 => 's',
        0o020000 => 'c',
        0o060000 => 'b',
        _ => '?',
    });
    for i in (0..3).rev() {
        let bits = (mode >> (i * 3)) & 0o7;
        s.push(if bits & 4 != 0 { 'r' } else { '-' });
        s.push(if bits & 2 != 0 { 'w' } else { '-' });
        let special = mode & (0o1000 << i) != 0;
        s.push(match (bits & 1 != 0, special, i == 0) {
            (true, true, true) => 't',
            (false, true, true) => 'T',
            (true, true, false) => 's',
            (false, true, false) => 'S',
            (true, false, _) => 'x',
            (false, false, _) => '-',
        });
    }
    s
}

fn format_permissions_colored(mode: u32) -> String {
    format_permissions(mode)
        .chars()
        .enumerate()
        .map(|(i, ch)| {
            // Position 0 is the file type, where 's' means socket, not setuid.
            let color = match (i, ch) {
                (0, 'd') => Color::Blue,
                (0, '-') => Color::Grey,
                (0, _) => Color::Cyan,
                (_, 'r') => Color::Yellow,
                (_, 'w') => Color::Red,
                (_, 'x') => Color::Green,
                (_, 's') => Color::Magenta,
                (_, 'S') => Color::DarkMagenta,
                (_, 't') => Color::Cyan,
                (_, 'T') => Color::DarkCyan,
                _ => Color::Grey,
            };
            ch.with(color).to_string()
        })
        .collect()
}

/// Like ls: entries older than six months or from the future show the year instead of the time.
fn format_date(time: DateTime<Local>, now: DateTime<Local>) -> String {
    let six_months = chrono::Duration::seconds(31_556_952 / 2);
    if time > now || now - time > six_months {
        time.format("%b %d  %Y").to_string()
    } else {
        time.format("%b %d %H:%M").to_string()
    }
}

fn format_permissions_octal(mode: u32) -> String {
    format!("{:04o}", mode & 0o7777)
}

fn format_size(size: u64) -> String {
    const UNITS: &[&str] = &["B", "K", "M", "G", "T"];
    let mut size = size as f64;
    let mut unit_idx = 0;
    while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
        size /= 1024.0;
        unit_idx += 1;
    }
    if unit_idx == 0 {
        format!("{:.0} {}", size, UNITS[unit_idx])
    } else {
        format!("{:.1} {}", size, UNITS[unit_idx])
    }
}

#[cfg(test)]
mod tests {
    use super::{escape_terminal_text, file_uri};
    use std::path::Path;

    #[test]
    fn classify_suffixes_match_ls() {
        use crate::fs::entry::Entry;
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("elx-classify-test-{}", std::process::id()));
        std::fs::create_dir_all(root.join("dir")).unwrap();
        std::fs::write(root.join("plain"), "").unwrap();
        std::fs::write(root.join("exe"), "").unwrap();
        std::fs::set_permissions(root.join("exe"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink("dir", root.join("link")).unwrap();
        let fifo = std::ffi::CString::new(root.join("fifo").to_str().unwrap()).unwrap();
        // SAFETY: fifo is a valid NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o644) }, 0);
        let _socket = std::os::unix::net::UnixListener::bind(root.join("sock")).unwrap();
        let suffix =
            |name: &str| super::classify_suffix(&Entry::from_path(root.join(name)).unwrap());
        let got = ["dir", "plain", "exe", "link", "fifo", "sock"].map(suffix);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(got, ["/", "", "*", "@", "|", "="]);
    }

    #[test]
    fn old_and_future_dates_show_the_year() {
        use chrono::{Local, TimeZone};
        let now = Local.with_ymd_and_hms(2026, 11, 28, 12, 0, 0).unwrap();
        let at = |y, m, d| Local.with_ymd_and_hms(y, m, d, 9, 5, 0).unwrap();
        assert_eq!(super::format_date(at(2026, 11, 1), now), "Nov 01 09:05");
        assert_eq!(super::format_date(at(2026, 6, 15), now), "Jun 15 09:05");
        assert_eq!(super::format_date(at(2019, 3, 14), now), "Mar 14  2019");
        assert_eq!(super::format_date(at(2026, 12, 1), now), "Dec 01  2026");
    }

    #[test]
    fn file_uri_percent_encodes_unsafe_bytes() {
        assert_eq!(file_uri(Path::new("/tmp/a b#c")), "file:///tmp/a%20b%23c");
    }

    #[test]
    fn escapes_terminal_controls_and_preserves_readable_unicode() {
        assert_eq!(
            escape_terminal_text("файл界\n\r\t\x1b\x07\u{009b}\u{202e}"),
            "файл界\\n\\r\\t\\u{1b}\\u{7}\\u{9b}\\u{202e}"
        );
        assert_ne!(escape_terminal_text("a\n"), escape_terminal_text("a\\n"));
    }

    #[test]
    fn colored_permissions_distinguish_special_bits_from_file_type() {
        use crossterm::style::{Color, Stylize};
        let socket = super::format_permissions_colored(0o140600);
        assert!(socket.starts_with(&'s'.with(Color::Cyan).to_string()));
        let setuid = super::format_permissions_colored(0o104755);
        assert!(setuid.contains(&'s'.with(Color::Magenta).to_string()));
        let sticky = super::format_permissions_colored(0o041777);
        assert!(sticky.ends_with(&'t'.with(Color::Cyan).to_string()));
    }

    #[test]
    fn permissions_show_special_bits_and_file_types() {
        for (mode, expected) in [
            (0o104755, "-rwsr-xr-x"),
            (0o102644, "-rw-r-Sr--"),
            (0o104644, "-rwSr--r--"),
            (0o102755, "-rwxr-sr-x"),
            (0o041777, "drwxrwxrwt"),
            (0o041766, "drwxrw-rwT"),
            (0o120777, "lrwxrwxrwx"),
            (0o010600, "prw-------"),
            (0o140600, "srw-------"),
            (0o020600, "crw-------"),
            (0o060600, "brw-------"),
        ] {
            assert_eq!(super::format_permissions(mode), expected);
        }
    }
}
