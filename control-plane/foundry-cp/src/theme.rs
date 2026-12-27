use ratatui::style::Color;

/// High-contrast operator palette shared by the TUI.
/// Colors are explicit RGB so terminal themes cannot remap ANSI black/gray
/// onto a light or gray-blue canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub bg: Color,
    pub panel: Color,
    pub fg: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_dim: Color,
    pub amber: Color,
    pub red: Color,
    pub border_idle: Color,
    pub highlight_fg: Color,
}

impl Palette {
    pub const fn foundry_dark() -> Self {
        Self {
            bg: Color::Rgb(0, 0, 0),
            panel: Color::Rgb(0, 0, 0),
            fg: Color::Rgb(232, 232, 232),
            muted: Color::Rgb(176, 184, 180),
            accent: Color::Rgb(0, 230, 118),
            accent_dim: Color::Rgb(88, 168, 122),
            amber: Color::Rgb(255, 179, 0),
            red: Color::Rgb(255, 82, 82),
            border_idle: Color::Rgb(120, 140, 130),
            highlight_fg: Color::Rgb(0, 0, 0),
        }
    }

    pub fn for_theme(theme: &str) -> Self {
        match theme {
            // Additional named palettes can be added here without changing call sites.
            "droid" | "foundry" | "" => Self::foundry_dark(),
            _ => Self::foundry_dark(),
        }
    }

    pub fn relative_luminance(color: Color) -> f32 {
        let (r, g, b) = match color {
            Color::Rgb(r, g, b) => (r, g, b),
            Color::Black => (0, 0, 0),
            Color::White => (255, 255, 255),
            _ => (128, 128, 128),
        };
        let chan = |c: u8| {
            let s = c as f32 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * chan(r) + 0.7152 * chan(g) + 0.0722 * chan(b)
    }

    pub fn contrast_ratio(a: Color, b: Color) -> f32 {
        let l1 = Self::relative_luminance(a);
        let l2 = Self::relative_luminance(b);
        let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }
}

pub fn product_title(theme: &str) -> String {
    let theme = theme.trim();
    if theme.is_empty() || theme == "droid" {
        "FOUNDRY CONTROL PLANE".into()
    } else {
        format!("{} CONTROL PLANE", theme.to_ascii_uppercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_palette_meets_contrast_targets() {
        let p = Palette::foundry_dark();
        assert_eq!(p.bg, Color::Rgb(0, 0, 0));
        assert!(Palette::contrast_ratio(p.fg, p.bg) >= 7.0);
        assert!(Palette::contrast_ratio(p.muted, p.bg) >= 4.5);
        assert!(Palette::contrast_ratio(p.accent, p.bg) >= 4.5);
        assert!(Palette::contrast_ratio(p.accent_dim, p.bg) >= 4.5);
        assert!(Palette::contrast_ratio(p.border_idle, p.bg) >= 3.0);
        assert!(Palette::contrast_ratio(p.amber, p.bg) >= 4.5);
        assert!(Palette::contrast_ratio(p.red, p.bg) >= 4.5);
    }

    #[test]
    fn unknown_theme_keeps_readable_dark_palette() {
        let p = Palette::for_theme("custom");
        assert_eq!(p.bg, Color::Rgb(0, 0, 0));
        assert!(Palette::contrast_ratio(p.fg, p.bg) >= 7.0);
    }
}
