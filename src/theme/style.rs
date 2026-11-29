use crossterm::style::{Attribute, Color, ContentStyle};

/// Parses a style in git's color syntax: up to two colors (foreground, then background) and any
/// number of attributes, e.g. `"bold brightblue"`, `"#ff8800 black"`, `"208"`, `"ul"`.
/// `normal` leaves its color slot unset; `default` is the terminal's own color.
pub fn parse_style(text: &str) -> Result<ContentStyle, String> {
    let mut style = ContentStyle::new();
    let mut colors = 0;
    for word in text.split_whitespace() {
        let lower = word.to_ascii_lowercase();
        if let Some(attribute) = parse_attribute(&lower) {
            style.attributes.set(attribute);
            continue;
        }
        let color = parse_color(&lower)
            .ok_or_else(|| format!("unknown color or attribute '{word}' in \"{text}\""))?;
        match colors {
            0 => style.foreground_color = color,
            1 => style.background_color = color,
            _ => {
                return Err(format!(
                    "\"{text}\" has more than two colors (foreground, background)"
                ));
            }
        }
        colors += 1;
    }
    Ok(style)
}

/// `content` in `style` as one SGR sequence, the content and one reset. 16-color palette indexes
/// get the short codes (`94`, not `38;5;12`): output is often large (`elx -Tla` on a big tree),
/// and the terminal has to parse every byte. An empty style writes the content alone.
pub struct Painted<D> {
    pub style: ContentStyle,
    pub content: D,
}

impl<D: std::fmt::Display> std::fmt::Display for Painted<D> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if is_empty(self.style) {
            return self.content.fmt(f);
        }
        f.write_str("\x1b[")?;
        push_codes(self.style, f, false);
        write!(f, "m{}\x1b[0m", self.content)
    }
}

pub fn is_empty(style: ContentStyle) -> bool {
    style.foreground_color.is_none()
        && style.background_color.is_none()
        && style.attributes.is_empty()
}

/// Appends the SGR parameters of `style`, `;`-separated, without `ESC [` and `m`; `after` says
/// whether parameters precede them in `out`.
pub fn push_codes<W: std::fmt::Write>(style: ContentStyle, out: &mut W, after: bool) {
    const ATTRIBUTES: [(Attribute, u8); 13] = [
        (Attribute::Bold, 1),
        (Attribute::Dim, 2),
        (Attribute::Italic, 3),
        (Attribute::Underlined, 4),
        (Attribute::SlowBlink, 5),
        (Attribute::Reverse, 7),
        (Attribute::CrossedOut, 9),
        (Attribute::NormalIntensity, 22),
        (Attribute::NoItalic, 23),
        (Attribute::NoUnderline, 24),
        (Attribute::NoBlink, 25),
        (Attribute::NoReverse, 27),
        (Attribute::NotCrossedOut, 29),
    ];
    let mut first = !after;
    let mut separate = |out: &mut W| {
        if !std::mem::take(&mut first) {
            let _ = out.write_char(';');
        }
    };
    for (attribute, code) in ATTRIBUTES {
        if style.attributes.has(attribute) {
            separate(out);
            let _ = write!(out, "{code}");
        }
    }
    for (color, base, bright, extended, reset) in [
        (style.foreground_color, 30, 90, 38, 39),
        (style.background_color, 40, 100, 48, 49),
    ] {
        let Some(color) = color else { continue };
        separate(out);
        let _ = match color {
            Color::Reset => write!(out, "{reset}"),
            Color::Rgb { r, g, b } => write!(out, "{extended};2;{r};{g};{b}"),
            color => match palette_index(color) {
                Some(n) if n < 8 => write!(out, "{}", base + n),
                Some(n) if n < 16 => write!(out, "{}", bright + n - 8),
                Some(n) => write!(out, "{extended};5;{n}"),
                None => Ok(()),
            },
        };
    }
}

/// crossterm's named colors are the 16 palette entries; `parse_style` only makes `AnsiValue`s.
fn palette_index(color: Color) -> Option<u8> {
    Some(match color {
        Color::AnsiValue(n) => return Some(n),
        Color::Black => 0,
        Color::DarkRed => 1,
        Color::DarkGreen => 2,
        Color::DarkYellow => 3,
        Color::DarkBlue => 4,
        Color::DarkMagenta => 5,
        Color::DarkCyan => 6,
        Color::Grey => 7,
        Color::DarkGrey => 8,
        Color::Red => 9,
        Color::Green => 10,
        Color::Yellow => 11,
        Color::Blue => 12,
        Color::Magenta => 13,
        Color::Cyan => 14,
        Color::White => 15,
        _ => return None,
    })
}

/// `style` in the syntax `parse_style` reads, for `--print-theme` of styles that came from
/// `LS_COLORS`.
pub fn style_text(style: ContentStyle) -> String {
    const NAMES: [&str; 8] = [
        "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
    ];
    const WORDS: [(Attribute, &str); 13] = [
        (Attribute::Bold, "bold"),
        (Attribute::Dim, "dim"),
        (Attribute::Italic, "italic"),
        (Attribute::Underlined, "ul"),
        (Attribute::SlowBlink, "blink"),
        (Attribute::Reverse, "reverse"),
        (Attribute::CrossedOut, "strike"),
        (Attribute::NormalIntensity, "no-bold"),
        (Attribute::NoItalic, "no-italic"),
        (Attribute::NoUnderline, "no-ul"),
        (Attribute::NoBlink, "no-blink"),
        (Attribute::NoReverse, "no-reverse"),
        (Attribute::NotCrossedOut, "no-strike"),
    ];
    let color =
        |color: Option<Color>| match color.map(|c| palette_index(c).map_or(c, Color::AnsiValue)) {
            None => "normal".to_string(),
            Some(Color::Reset) => "default".to_string(),
            Some(Color::AnsiValue(n)) if n < 8 => NAMES[n as usize].to_string(),
            Some(Color::AnsiValue(n)) if n < 16 => format!("bright{}", NAMES[n as usize - 8]),
            Some(Color::AnsiValue(n)) => n.to_string(),
            Some(Color::Rgb { r, g, b }) => format!("#{r:02x}{g:02x}{b:02x}"),
            Some(_) => "normal".to_string(),
        };
    let mut words: Vec<String> = WORDS
        .iter()
        .filter(|(a, _)| style.attributes.has(*a))
        .map(|(_, w)| w.to_string())
        .collect();
    if style.foreground_color.is_some() || style.background_color.is_some() {
        words.push(color(style.foreground_color));
    }
    if style.background_color.is_some() {
        words.push(color(style.background_color));
    }
    if words.is_empty() {
        words.push("normal".to_string());
    }
    words.join(" ")
}

/// `top` laid over `base`: colors `top` sets replace those of `base`, its attributes are added,
/// and its `no-` attributes remove the ones they turn off (`no-bold` drops bold from `base`).
pub fn overlay(base: ContentStyle, top: ContentStyle) -> ContentStyle {
    const OFF: [(Attribute, &[Attribute]); 6] = [
        (
            Attribute::NormalIntensity,
            &[Attribute::Bold, Attribute::Dim],
        ),
        (Attribute::NoItalic, &[Attribute::Italic]),
        (Attribute::NoUnderline, &[Attribute::Underlined]),
        (Attribute::NoBlink, &[Attribute::SlowBlink]),
        (Attribute::NoReverse, &[Attribute::Reverse]),
        (Attribute::NotCrossedOut, &[Attribute::CrossedOut]),
    ];
    let mut style = base;
    style.foreground_color = top.foreground_color.or(base.foreground_color);
    style.background_color = top.background_color.or(base.background_color);
    style.underline_color = top.underline_color.or(base.underline_color);
    let mut added = top.attributes;
    for (off, turned_off) in OFF {
        if added.has(off) {
            added.unset(off);
            for attribute in turned_off {
                style.attributes.unset(*attribute);
            }
        }
    }
    style.attributes.extend(added);
    style
}

/// `None` inside `Some` is `normal`: the word is a color, but sets nothing.
fn parse_color(word: &str) -> Option<Option<Color>> {
    // crossterm writes named colors as 256-palette indexes 0-15: git's "blue" is index 4,
    // "brightblue" index 12 (crossterm's Color::Blue).
    const NAMES: [&str; 8] = [
        "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
    ];
    if word == "normal" {
        return Some(None);
    }
    if word == "default" {
        return Some(Some(Color::Reset));
    }
    let (bright, name) = match word.strip_prefix("bright") {
        Some(name) => (8, name),
        None => (0, word),
    };
    if let Some(index) = NAMES.iter().position(|n| *n == name) {
        return Some(Some(Color::AnsiValue(index as u8 + bright)));
    }
    if let Some(hex) = word.strip_prefix('#') {
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        return Some(Some(Color::Rgb {
            r: channel(0)?,
            g: channel(2)?,
            b: channel(4)?,
        }));
    }
    if word.bytes().all(|b| b.is_ascii_digit()) {
        return word.parse::<u8>().ok().map(|n| Some(Color::AnsiValue(n)));
    }
    None
}

fn parse_attribute(word: &str) -> Option<Attribute> {
    let (off, name) = match word.strip_prefix("no-").or_else(|| word.strip_prefix("no")) {
        Some(name) if !name.is_empty() => (true, name),
        _ => (false, word),
    };
    Some(match (name, off) {
        ("bold", false) => Attribute::Bold,
        ("dim", false) => Attribute::Dim,
        ("bold" | "dim", true) => Attribute::NormalIntensity,
        ("italic", false) => Attribute::Italic,
        ("italic", true) => Attribute::NoItalic,
        ("ul" | "underline", false) => Attribute::Underlined,
        ("ul" | "underline", true) => Attribute::NoUnderline,
        ("blink", false) => Attribute::SlowBlink,
        ("blink", true) => Attribute::NoBlink,
        ("reverse", false) => Attribute::Reverse,
        ("reverse", true) => Attribute::NoReverse,
        ("strike", false) => Attribute::CrossedOut,
        ("strike", true) => Attribute::NotCrossedOut,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::parse_style;
    use crossterm::style::{Attribute, Color};

    #[test]
    fn git_color_names_map_to_palette_indexes() {
        let fg = |s: &str| parse_style(s).unwrap().foreground_color;
        assert_eq!(fg("blue"), Some(Color::AnsiValue(4)));
        assert_eq!(fg("brightblue"), Some(Color::AnsiValue(12)));
        assert_eq!(fg("white"), Some(Color::AnsiValue(7)));
        assert_eq!(fg("brightblack"), Some(Color::AnsiValue(8)));
        assert_eq!(fg("208"), Some(Color::AnsiValue(208)));
        assert_eq!(
            fg("#FF8800"),
            Some(Color::Rgb {
                r: 255,
                g: 136,
                b: 0
            })
        );
        assert_eq!(fg("default"), Some(Color::Reset));
        assert_eq!(fg("normal"), None);
        assert_eq!(fg(""), None);
    }

    #[test]
    fn second_color_is_background_and_attributes_combine() {
        let style = parse_style("bold red  ul black").unwrap();
        assert_eq!(style.foreground_color, Some(Color::AnsiValue(1)));
        assert_eq!(style.background_color, Some(Color::AnsiValue(0)));
        assert!(
            style.attributes.has(Attribute::Bold) && style.attributes.has(Attribute::Underlined)
        );
        let style = parse_style("normal blue").unwrap();
        assert_eq!(style.foreground_color, None);
        assert_eq!(style.background_color, Some(Color::AnsiValue(4)));
        assert!(
            parse_style("no-bold nodim")
                .unwrap()
                .attributes
                .has(Attribute::NormalIntensity)
        );
    }

    #[test]
    fn overlay_keeps_unset_parts_of_the_base() {
        use super::overlay;
        let base = parse_style("bold brightblue").unwrap();
        assert_eq!(
            overlay(base, parse_style("dim").unwrap()),
            parse_style("bold dim brightblue").unwrap()
        );
        assert_eq!(
            overlay(base, parse_style("red").unwrap()),
            parse_style("bold red").unwrap()
        );
        assert_eq!(
            overlay(base, parse_style("no-bold").unwrap()),
            parse_style("brightblue").unwrap()
        );
        assert_eq!(overlay(base, parse_style("normal").unwrap()), base);
    }

    #[test]
    fn painted_uses_one_short_sequence() {
        use super::Painted;
        let paint = |s: &str| {
            Painted {
                style: parse_style(s).unwrap(),
                content: "x",
            }
            .to_string()
        };
        assert_eq!(paint("bold brightblue"), "\x1b[1;94mx\x1b[0m");
        assert_eq!(paint("red black"), "\x1b[31;40mx\x1b[0m");
        assert_eq!(paint("208 #010203"), "\x1b[38;5;208;48;2;1;2;3mx\x1b[0m");
        assert_eq!(paint("default ul"), "\x1b[4;39mx\x1b[0m");
        assert_eq!(paint("normal"), "x");
    }

    #[test]
    fn style_text_round_trips() {
        for text in [
            "bold brightblue",
            "normal",
            "208",
            "#0a0b0c",
            "ul normal red",
            "dim default",
            "bold italic red black",
        ] {
            let style = parse_style(text).unwrap();
            assert_eq!(
                parse_style(&super::style_text(style)).unwrap(),
                style,
                "{text}"
            );
        }
    }

    #[test]
    fn bad_styles_are_errors() {
        for bad in [
            "blu",
            "red green blue",
            "256",
            "#12345",
            "#gggggg",
            "dark_grey",
            "no-",
        ] {
            assert!(parse_style(bad).is_err(), "{bad}");
        }
    }
}
