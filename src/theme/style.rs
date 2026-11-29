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
