use crate::config::GitIgnoreMode;
use crate::display::DisplayOptions;
use crate::fs::entry::Entry;
use crate::git::GitStatus;
use crate::theme::Theme;
use crate::theme::colors::{Palette, Role};
use crate::theme::style::Painted;
use crate::theme::style::overlay;
use chrono::{DateTime, Local};
use crossterm::style::ContentStyle;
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

/// `escape_terminal_text` for names as stored on disk: bytes that are not UTF-8 become `\xNN`
/// (a real backslash is `\\`, so this cannot be confused with a name containing `\xff`).
pub fn escape_terminal_os(text: &std::ffi::OsStr) -> String {
    use std::fmt::Write;
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::new();
    for chunk in text.as_bytes().utf8_chunks() {
        out.push_str(&escape_terminal_text(chunk.valid()));
        for byte in chunk.invalid() {
            let _ = write!(out, "\\x{byte:02x}");
        }
    }
    out
}

/// Control characters, the bidirectional formatting characters that reorder what follows, and
/// invisible characters that make two names look the same (zero-width space, word joiner, BOM,
/// soft hyphen, Hangul fillers, line and paragraph separators). ZWJ, ZWNJ, variation selectors and
/// tag characters stay: emoji sequences, flags and several scripts need them.
pub fn is_unsafe_char(ch: char) -> bool {
    ch.is_control()
        || matches!(
            ch,
            '\u{00ad}'
                | '\u{034f}'
                | '\u{115f}'
                | '\u{1160}'
                | '\u{17b4}'
                | '\u{17b5}'
                | '\u{180e}'
                | '\u{200b}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{2060}'
                ..='\u{2064}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}' | '\u{e0001}'
        )
        || matches!(ch, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Escape terminal controls and bidirectional formatting without changing filesystem paths.
pub fn escape_terminal_text(text: &str) -> String {
    let mut escaped = String::new();
    for ch in text.chars() {
        if is_unsafe_char(ch) {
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

/// `file://HOST/path`, like GNU ls: the host lets a terminal tell a link on this machine from one
/// on a machine reached over ssh, where opening the path locally would be wrong.
pub fn file_uri(path: &Path) -> String {
    static HOST: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    file_uri_on(HOST.get_or_init(hostname), path)
}

fn hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: the buffer is valid for its length; gethostname writes at most that much.
    let ok = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0;
    let end = buf.iter().position(|b| *b == 0).unwrap_or(0);
    if ok {
        String::from_utf8_lossy(&buf[..end]).into_owned()
    } else {
        String::new()
    }
}

fn file_uri_on(host: &str, path: &Path) -> String {
    use std::fmt::Write;
    use std::os::unix::ffi::OsStrExt;

    let mut uri = String::from("file://");
    for byte in host
        .bytes()
        .chain(path.as_os_str().as_bytes().iter().copied())
    {
        let byte = &byte;
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(*byte as char);
            }
            _ => {
                let _ = write!(uri, "%{byte:02X}");
            }
        }
    }
    uri
}

/// The name's style, with `name_ignored` laid over it for gitignored entries in `dim` mode.
pub(crate) fn name_style(theme: &Theme, options: &DisplayOptions, entry: &Entry) -> ContentStyle {
    let style = theme.colors.name_style(entry);
    if options.git_ignore == GitIgnoreMode::Dim && entry.git_status == Some(GitStatus::Ignored) {
        overlay(style, theme.colors.style(Role::NameIgnored))
    } else {
        style
    }
}

pub(crate) fn colored_name(
    theme: &Theme,
    options: &DisplayOptions,
    entry: &Entry,
    safe_name: &str,
) -> String {
    if !options.color {
        safe_name.to_string()
    } else {
        Painted {
            style: name_style(theme, options, entry),
            content: safe_name,
        }
        .to_string()
    }
}

/// `ls -F` indicators. Symlinks shown with their `-> target` get none, like `ls -lF`.
pub(crate) fn classify_suffix(entry: &Entry) -> &'static str {
    use std::os::unix::fs::FileTypeExt;
    let Some(ft) = entry.file_type else {
        return "";
    };
    if ft.is_dir() {
        "/"
    } else if ft.is_symlink() {
        "@"
    } else if ft.is_fifo() {
        "|"
    } else if ft.is_socket() {
        "="
    } else if ft.is_file() && entry.mode().is_some_and(|m| m & 0o111 != 0) {
        "*"
    } else {
        ""
    }
}

pub(crate) fn should_hyperlink(options: &DisplayOptions, entry: &Entry) -> bool {
    if !options.hyperlinks.enabled {
        return false;
    }
    if entry.is_dir() {
        return options.hyperlinks.dirs;
    }
    if entry.is_symlink() {
        return options.hyperlinks.symlinks;
    }
    if entry.mode().is_some_and(|m| m & 0o111 != 0) {
        return options.hyperlinks.executables;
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
    /// One "now" per run: dates near the six-month cutoff do not flip between lines.
    now: DateTime<Local>,
}

impl<'a> ColumnFormatter<'a> {
    pub fn new(theme: &'a Theme, options: &'a DisplayOptions) -> Self {
        Self {
            theme,
            options,
            users: UsersCache::new(),
            now: Local::now(),
        }
    }

    /// What `ls -l` prints for an entry whose metadata could not be read: `?` for every value,
    /// the type letter when `readdir` gave the type.
    fn unknown_cell(&self, col: Column, entry: &Entry) -> Cell {
        use crate::config::PermissionsFormat;
        let content = match (col, self.options.permissions_format) {
            (Column::Permissions, PermissionsFormat::Symbolic) => {
                format!("{}?????????", type_letter(entry.file_type))
            }
            (Column::Permissions, PermissionsFormat::Octal) => "????".to_string(),
            (Column::Permissions, PermissionsFormat::Both) => {
                format!("{}????????? ????", type_letter(entry.file_type))
            }
            (Column::Permissions, PermissionsFormat::None) => String::new(),
            _ => "?".to_string(),
        };
        Cell {
            width: content.len(),
            content,
        }
    }

    pub fn format_column(&self, col: Column, entry: &Entry) -> Cell {
        // The git and name columns do not need it; every other column shows `?` without it.
        let metadata = entry.metadata.as_ref();

        match col {
            Column::Permissions => {
                use crate::config::PermissionsFormat;
                let Some(metadata) = metadata else {
                    return self.unknown_cell(col, entry);
                };

                let (content, width) = match self.options.permissions_format {
                    PermissionsFormat::Symbolic => {
                        let c = if self.options.color {
                            format_permissions_colored(&self.theme.colors, metadata.mode())
                        } else {
                            format_permissions(metadata.mode())
                        };
                        (c, 10usize)
                    }
                    PermissionsFormat::Octal => {
                        let oct = format_permissions_octal(metadata.mode());
                        let c = if self.options.color {
                            self.theme.colors.paint(Role::PermOctal, oct).to_string()
                        } else {
                            oct
                        };
                        (c, 4usize)
                    }
                    PermissionsFormat::Both => {
                        let sym = if self.options.color {
                            format_permissions_colored(&self.theme.colors, metadata.mode())
                        } else {
                            format_permissions(metadata.mode())
                        };
                        let oct = format_permissions_octal(metadata.mode());
                        let c = if self.options.color {
                            format!("{} {}", sym, self.theme.colors.paint(Role::PermOctal, oct))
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
                let Some(metadata) = metadata else {
                    return self.unknown_cell(col, entry);
                };
                let content = metadata.nlink().to_string();
                let width = content.len();
                Cell { content, width }
            }
            Column::Owner => {
                let Some(metadata) = metadata else {
                    return self.unknown_cell(col, entry);
                };
                let uid = metadata.uid();

                let owner_name = self
                    .users
                    .get_user_by_uid(uid)
                    .map(|u| escape_terminal_os(u.name()))
                    .unwrap_or_else(|| uid.to_string());

                let width = owner_name.width();
                let content = if !self.options.color {
                    owner_name
                } else {
                    self.theme.colors.paint(Role::Owner, owner_name).to_string()
                };
                Cell { content, width }
            }
            Column::Group => {
                let Some(metadata) = metadata else {
                    return self.unknown_cell(col, entry);
                };
                let gid = metadata.gid();

                let group_name = self
                    .users
                    .get_group_by_gid(gid)
                    .map(|g| escape_terminal_os(g.name()))
                    .unwrap_or_else(|| gid.to_string());

                let width = group_name.width();
                let content = if !self.options.color {
                    group_name
                } else {
                    self.theme.colors.paint(Role::Group, group_name).to_string()
                };
                Cell { content, width }
            }
            Column::Size => {
                let Some(metadata) = metadata else {
                    return self.unknown_cell(col, entry);
                };
                use std::os::unix::fs::FileTypeExt;
                let file_type = metadata.file_type();
                let size_text = if file_type.is_block_device() || file_type.is_char_device() {
                    // Like ls: a device has no size, its numbers say which one it is.
                    let rdev = metadata.rdev();
                    format!("{}, {}", libc::major(rdev), libc::minor(rdev))
                } else if self.options.bytes {
                    entry.size().to_string()
                } else {
                    format_size(entry.size())
                };
                let width = size_text.len();
                let content = if !self.options.color {
                    size_text
                } else {
                    self.theme.colors.paint(Role::Size, size_text).to_string()
                };
                Cell { content, width }
            }
            Column::Date => {
                let Some(metadata) = metadata else {
                    return self.unknown_cell(col, entry);
                };
                let modified: DateTime<Local> =
                    metadata.modified().map(|t| t.into()).unwrap_or(self.now);
                let date_str = format_date(modified, self.now);
                let width = date_str.len();
                let content = if !self.options.color {
                    date_str
                } else {
                    self.theme.colors.paint(Role::Date, date_str).to_string()
                };
                Cell { content, width }
            }
            Column::Git => {
                let (symbol, role) = match entry.git_status {
                    Some(GitStatus::Conflict) => ("U", Some(Role::GitConflict)),
                    Some(GitStatus::Modified) => ("M", Some(Role::GitModified)),
                    Some(GitStatus::Added) => ("A", Some(Role::GitAdded)),
                    Some(GitStatus::Deleted) => ("D", Some(Role::GitDeleted)),
                    Some(GitStatus::Untracked) => ("?", Some(Role::GitUntracked)),
                    Some(GitStatus::Ignored) => ("!", Some(Role::GitIgnored)),
                    _ => (" ", None),
                };

                let content = match role.filter(|_| self.options.color) {
                    Some(role) => self.theme.colors.paint(role, symbol).to_string(),
                    None => symbol.to_string(),
                };
                Cell { content, width: 1 }
            }
            Column::Name => name_cell(self.theme, self.options, entry, true),
        }
    }
}

/// Icon, colored name, classify suffix and (with `show_target`) ` -> target`, hyperlinked as a whole.
/// Grid view passes `show_target = false`; long and tree views show symlink targets.
pub(crate) fn name_cell(
    theme: &Theme,
    options: &DisplayOptions,
    entry: &Entry,
    show_target: bool,
) -> Cell {
    use std::fmt::Write;
    let mut content = String::new();
    let mut width = 0;
    if options.icons {
        let icon = theme.icons.get_icon(entry);
        if options.color {
            let _ = write!(
                content,
                "{} ",
                Painted {
                    style: name_style(theme, options, entry),
                    content: icon,
                }
            );
        } else {
            let _ = write!(content, "{icon} ");
        }
        width += icon.width() + 1;
    }
    let safe_name = escape_terminal_os(&entry.raw_name);
    width += safe_name.width();
    content.push_str(&colored_name(theme, options, entry, &safe_name));
    let target = entry.link_target.as_ref().filter(|_| show_target);
    // Like ls -lF: a symlink shown with its target gets no indicator.
    if options.classify && target.is_none() {
        let suffix = classify_suffix(entry);
        content.push_str(suffix);
        width += suffix.len();
    }
    if let Some(target) = target {
        let target = escape_terminal_os(target.as_os_str());
        width += target.width() + 4;
        if options.color {
            let _ = write!(
                content,
                " -> {}",
                theme.colors.paint(Role::SymlinkTarget, target)
            );
        } else {
            let _ = write!(content, " -> {target}");
        }
    }
    if should_hyperlink(options, entry) {
        content = wrap_hyperlink(&file_uri(&entry.abs_path), &content);
    }
    Cell { content, width }
}

/// The first letter of a permission string, from a file type alone; `?` when it is unknown.
fn type_letter(file_type: Option<std::fs::FileType>) -> char {
    use std::os::unix::fs::FileTypeExt;
    match file_type {
        Some(t) if t.is_dir() => 'd',
        Some(t) if t.is_symlink() => 'l',
        Some(t) if t.is_fifo() => 'p',
        Some(t) if t.is_socket() => 's',
        Some(t) if t.is_char_device() => 'c',
        Some(t) if t.is_block_device() => 'b',
        Some(t) if t.is_file() => '-',
        _ => '?',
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

/// Switches style only where it changes and resets once at the end: a long listing repeats
/// this on every line, and per-character resets were most of its bytes.
fn format_permissions_colored(colors: &Palette, mode: u32) -> String {
    use crate::theme::style::{is_empty, push_codes};
    let mut out = String::with_capacity(64);
    let mut current: Option<ContentStyle> = None;
    for (i, ch) in format_permissions(mode).chars().enumerate() {
        // Position 0 is the file type, where 's' means socket, not setuid.
        let role = match (i, ch) {
            (0, 'd') => Role::PermTypeDir,
            (0, '-') => Role::PermTypeFile,
            (0, _) => Role::PermTypeOther,
            (_, 'r') => Role::PermRead,
            (_, 'w') => Role::PermWrite,
            (_, 'x') => Role::PermExec,
            (_, 's') => Role::PermSetuid,
            (_, 'S') => Role::PermSetuidNoexec,
            (_, 't') => Role::PermSticky,
            (_, 'T') => Role::PermStickyNoexec,
            _ => Role::PermNone,
        };
        let style = colors.style(role);
        if current != Some(style) {
            // A foreground-only style replaces another one without a reset; anything else
            // (attributes, background, or no color) starts from a reset.
            let fg_only = |s: ContentStyle| {
                s.foreground_color.is_some()
                    && s.background_color.is_none()
                    && s.attributes.is_empty()
            };
            out.push_str("\x1b[");
            let reset = !current.is_some_and(fg_only) || !fg_only(style);
            if reset {
                out.push('0');
            }
            push_codes(style, &mut out, reset);
            out.push('m');
            current = Some(style);
        }
        out.push(ch);
    }
    if current.is_some_and(|s| !is_empty(s)) {
        out.push_str("\x1b[0m");
    }
    out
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
    if size < 1024 {
        return format!("{size} B");
    }
    let mut value = size as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    // 1023.96 K would print as "1024.0 K": that is 1.0 M.
    if (value * 10.0).round() >= 10240.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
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
        assert_eq!(
            super::file_uri_on("", Path::new("/tmp/a b#c")),
            "file:///tmp/a%20b%23c"
        );
        assert_eq!(
            super::file_uri_on("box", Path::new("/tmp/x")),
            "file://box/tmp/x"
        );
        assert!(file_uri(Path::new("/tmp/x")).ends_with("/tmp/x"));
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
    fn invisible_characters_are_escaped_but_joiners_stay() {
        use super::escape_terminal_text;
        assert_eq!(escape_terminal_text("a\u{200b}b"), "a\\u{200b}b");
        assert_eq!(escape_terminal_text("\u{feff}x"), "\\u{feff}x");
        assert_eq!(
            escape_terminal_text("soft\u{ad}hyphen"),
            "soft\\u{ad}hyphen"
        );
        let family = "👨\u{200d}👩\u{200d}👧";
        assert_eq!(escape_terminal_text(family), family, "ZWJ joins emoji");
        assert_eq!(
            escape_terminal_text("می\u{200c}خواهم"),
            "می\u{200c}خواهم",
            "ZWNJ in Persian"
        );
    }

    #[test]
    fn invalid_utf8_bytes_are_escaped_unambiguously() {
        use super::escape_terminal_os;
        use std::os::unix::ffi::OsStrExt;
        let os = |b: &[u8]| std::ffi::OsStr::from_bytes(b).to_os_string();
        assert_eq!(escape_terminal_os(&os(b"bad\xffname")), "bad\\xffname");
        assert_eq!(escape_terminal_os(&os(b"bad\\xffname")), "bad\\\\xffname");
        assert_eq!(escape_terminal_os(&os("файл\n".as_bytes())), "файл\\n");
        assert_eq!(escape_terminal_os(&os(b"\xc3\x28")), "\\xc3(");
    }

    #[test]
    fn colored_permissions_distinguish_special_bits_from_file_type() {
        let colors = super::Palette::builtin();
        let socket = super::format_permissions_colored(&colors, 0o140600);
        assert!(socket.starts_with("\x1b[0;96ms"), "{socket:?}");
        let setuid = super::format_permissions_colored(&colors, 0o104755);
        assert!(setuid.contains("\x1b[95ms"), "{setuid:?}");
        let sticky = super::format_permissions_colored(&colors, 0o041777);
        assert!(sticky.ends_with("\x1b[96mt\x1b[0m"), "{sticky:?}");
    }

    #[test]
    fn sizes_never_show_1024_of_a_unit() {
        use super::format_size;
        for (bytes, shown) in [
            (0, "0 B"),
            (1023, "1023 B"),
            (1024, "1.0 K"),
            (1536, "1.5 K"),
            (1_048_575, "1.0 M"),
            (1_048_576, "1.0 M"),
            (1_099_511_627_775, "1.0 T"),
            (5 << 50, "5120.0 T"),
        ] {
            assert_eq!(format_size(bytes), shown, "{bytes}");
        }
    }

    #[test]
    fn colored_permissions_switch_only_where_the_color_changes() {
        let colors = super::Palette::builtin();
        assert_eq!(
            super::format_permissions_colored(&colors, 0o100644),
            "\x1b[0;37m-\x1b[93mr\x1b[91mw\x1b[37m-\x1b[93mr\x1b[37m--\x1b[93mr\x1b[37m--\x1b[0m"
        );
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
