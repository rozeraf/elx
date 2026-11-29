use super::colors::{Palette, Role};
use crossterm::style::{Attribute, Color, ContentStyle};

/// Which `LS_COLORS` keys elx uses. The rest (`no`, `rs`, `mh`, `tw`, `ow`, `st`, `su`, `sg`,
/// `ca`, `do`, `mi`, `lc`, `rc`, `ec`, `cl`) has no role in elx.
const KEYS: &[(&str, &[Role])] = &[
    ("fi", &[Role::File]),
    ("di", &[Role::Dir]),
    ("ln", &[Role::Symlink, Role::SymlinkDir]),
    ("or", &[Role::BrokenSymlink]),
    ("ex", &[Role::Executable]),
    ("pi", &[Role::Pipe]),
    ("so", &[Role::Socket]),
    ("bd", &[Role::Device]),
    ("cd", &[Role::Device]),
];

/// Applies an `LS_COLORS` value: type keys to their roles, `*.ext` to extension styles.
/// Entries elx cannot use (unknown keys, patterns that are not `*.ext`, `ln=target`, bad SGR)
/// are skipped: the variable comes from dircolors, not from the elx config.
pub fn apply(palette: &mut Palette, value: &str) {
    for item in value.split(':') {
        let Some((key, sgr)) = item.split_once('=') else {
            continue;
        };
        let Some(style) = parse_sgr(sgr) else {
            continue;
        };
        if let Some(extension) = key.strip_prefix("*.") {
            if !extension.is_empty() && !extension.contains(['*', '?', '[']) {
                palette.set_extension(extension, style);
            }
        } else if let Some((_, roles)) = KEYS.iter().find(|(k, _)| *k == key) {
            for role in *roles {
                palette.set(*role, style);
            }
        }
    }
}

/// `01;38;5;208`-style SGR parameters. `None` for anything that is not a list of numbers
/// (`ln=target`); unknown codes are ignored like a terminal would.
pub fn parse_sgr(text: &str) -> Option<ContentStyle> {
    let codes: Vec<u8> = text
        .split(';')
        .map(|c| {
            if c.is_empty() {
                Some(0)
            } else {
                c.parse().ok()
            }
        })
        .collect::<Option<_>>()?;
    let mut style = ContentStyle::new();
    let mut codes = codes.into_iter();
    while let Some(code) = codes.next() {
        match code {
            0 => style = ContentStyle::new(),
            1 => style.attributes.set(Attribute::Bold),
            2 => style.attributes.set(Attribute::Dim),
            3 => style.attributes.set(Attribute::Italic),
            4 => style.attributes.set(Attribute::Underlined),
            5 | 6 => style.attributes.set(Attribute::SlowBlink),
            7 => style.attributes.set(Attribute::Reverse),
            9 => style.attributes.set(Attribute::CrossedOut),
            30..=37 => style.foreground_color = Some(Color::AnsiValue(code - 30)),
            90..=97 => style.foreground_color = Some(Color::AnsiValue(code - 90 + 8)),
            39 => style.foreground_color = Some(Color::Reset),
            40..=47 => style.background_color = Some(Color::AnsiValue(code - 40)),
            100..=107 => style.background_color = Some(Color::AnsiValue(code - 100 + 8)),
            49 => style.background_color = Some(Color::Reset),
            38 | 48 => {
                let color = match codes.next()? {
                    5 => Color::AnsiValue(codes.next()?),
                    2 => Color::Rgb {
                        r: codes.next()?,
                        g: codes.next()?,
                        b: codes.next()?,
                    },
                    _ => return None,
                };
                if code == 38 {
                    style.foreground_color = Some(color);
                } else {
                    style.background_color = Some(color);
                }
            }
            _ => {}
        }
    }
    Some(style)
}

#[cfg(test)]
mod tests {
    use super::{apply, parse_sgr};
    use crate::theme::colors::{Palette, Role};
    use crate::theme::style::parse_style;

    #[test]
    fn sgr_codes_become_styles() {
        let style = |s: &str| parse_style(s).unwrap();
        assert_eq!(parse_sgr("01;34"), Some(style("bold blue")));
        assert_eq!(parse_sgr("38;5;208"), Some(style("208")));
        assert_eq!(parse_sgr("38;2;1;2;3;48;5;0"), Some(style("#010203 black")));
        assert_eq!(parse_sgr("40;31;01"), Some(style("bold red black")));
        assert_eq!(parse_sgr("00"), Some(style("normal")));
        assert_eq!(parse_sgr("94;1"), Some(style("bold brightblue")));
        for bad in ["target", "38;5", "38;7;1", "1;x"] {
            assert_eq!(parse_sgr(bad), None, "{bad}");
        }
    }

    #[test]
    fn type_keys_and_extensions_map_to_roles() {
        let mut palette = Palette::builtin();
        apply(
            &mut palette,
            "rs=0:di=01;34:ln=target:or=40;31;01:ex=01;32:bd=40;33;01:*.tar=01;31:*.TXT=33:*~=90:mh=00:",
        );
        let style = |s: &str| parse_style(s).unwrap();
        assert_eq!(palette.style(Role::Dir), style("bold blue"));
        assert_eq!(
            palette.style(Role::Symlink),
            style("brightcyan"),
            "ln=target is skipped"
        );
        assert_eq!(palette.style(Role::BrokenSymlink), style("bold red black"));
        assert_eq!(palette.style(Role::Device), style("bold yellow black"));
        let toml = palette.to_toml();
        assert!(toml.contains("dir = \"bold blue\""), "{toml}");
        assert!(
            toml.contains("\"tar\" = \"bold red\"") && toml.contains("\"txt\" = \"yellow\""),
            "{toml}"
        );
        assert!(!toml.contains('~'), "{toml}");
    }
}
