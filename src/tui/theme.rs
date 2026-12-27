use ratatui::style::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeKind {
    #[default]
    AppleDark,
    MinimalSlate,
    CatppuccinMocha,
    NordFrost,
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg_base: Color,
    pub bg_panel: Color,
    pub bg_highlight: Color,
    pub border: Color,
    pub border_focus: Color,
    pub text: Color,
    pub subtext: Color,
    pub muted: Color,
    pub brand: Color,
    pub ai: Color,
    pub dev: Color,
    pub safe: Color,
    pub warn: Color,
    pub danger: Color,
    pub frozen: Color,
    pub pill_fg: Color,
}

impl ThemeKind {
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "apple" | "apple-dark" | "macos" | "default" | "minimal" => Self::AppleDark,
            "slate" | "minimal-slate" | "dark" => Self::MinimalSlate,
            "catppuccin" | "mocha" => Self::CatppuccinMocha,
            "nord" | "frost" => Self::NordFrost,
            _ => Self::AppleDark,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::AppleDark => Self::MinimalSlate,
            Self::MinimalSlate => Self::CatppuccinMocha,
            Self::CatppuccinMocha => Self::NordFrost,
            Self::NordFrost => Self::AppleDark,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AppleDark => "Apple Dark",
            Self::MinimalSlate => "Graphite",
            Self::CatppuccinMocha => "Mocha",
            Self::NordFrost => "Nord",
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            // Apple macOS Dark Mode HIG palette: neutral graphite surfaces, zero clashing neon.
            Self::AppleDark => ThemePalette {
                bg_base: Color::Rgb(20, 20, 22),      // #141416
                bg_panel: Color::Rgb(28, 28, 30),     // #1c1c1e (secondarySystemBackground)
                bg_highlight: Color::Rgb(44, 44, 46), // #2c2c2e (tertiarySystemFill)
                border: Color::Rgb(56, 56, 58),       // #38383a (separator)
                border_focus: Color::Rgb(72, 72, 74), // #48484a (opaqueSeparator)
                text: Color::Rgb(245, 245, 247),      // #f5f5f7 (Apple off-white)
                subtext: Color::Rgb(152, 152, 157),   // #98989d (secondaryLabel)
                muted: Color::Rgb(99, 99, 102),       // #636366 (tertiaryLabel)
                brand: Color::Rgb(10, 132, 255),      // #0a84ff (systemBlue)
                ai: Color::Rgb(94, 92, 230),          // #5e5ce6 (systemIndigo)
                dev: Color::Rgb(152, 152, 157),       // #98989d (neutral)
                safe: Color::Rgb(48, 209, 88),        // #30d158 (systemGreen)
                warn: Color::Rgb(255, 159, 10),       // #ff9f0a (systemOrange)
                danger: Color::Rgb(255, 69, 58),      // #ff453a (systemRed)
                frozen: Color::Rgb(100, 210, 255),    // #64d2ff (systemCyan)
                pill_fg: Color::Rgb(20, 20, 22),
            },
            Self::MinimalSlate => ThemePalette {
                bg_base: Color::Rgb(17, 18, 20),
                bg_panel: Color::Rgb(24, 25, 28),
                bg_highlight: Color::Rgb(36, 38, 43),
                border: Color::Rgb(48, 50, 56),
                border_focus: Color::Rgb(68, 71, 80),
                text: Color::Rgb(235, 237, 240),
                subtext: Color::Rgb(142, 148, 160),
                muted: Color::Rgb(86, 91, 102),
                brand: Color::Rgb(112, 178, 255),
                ai: Color::Rgb(138, 155, 235),
                dev: Color::Rgb(142, 148, 160),
                safe: Color::Rgb(98, 209, 146),
                warn: Color::Rgb(240, 185, 86),
                danger: Color::Rgb(238, 114, 114),
                frozen: Color::Rgb(120, 208, 240),
                pill_fg: Color::Rgb(17, 18, 20),
            },
            Self::CatppuccinMocha => ThemePalette {
                bg_base: Color::Rgb(30, 30, 46),
                bg_panel: Color::Rgb(24, 24, 37),
                bg_highlight: Color::Rgb(49, 50, 68),
                border: Color::Rgb(69, 71, 90),
                border_focus: Color::Rgb(88, 91, 112),
                text: Color::Rgb(205, 214, 244),
                subtext: Color::Rgb(166, 173, 200),
                muted: Color::Rgb(88, 91, 112),
                brand: Color::Rgb(137, 180, 250),
                ai: Color::Rgb(180, 190, 254),
                dev: Color::Rgb(148, 226, 213),
                safe: Color::Rgb(166, 227, 161),
                warn: Color::Rgb(249, 226, 175),
                danger: Color::Rgb(243, 139, 168),
                frozen: Color::Rgb(116, 199, 236),
                pill_fg: Color::Rgb(17, 17, 27),
            },
            Self::NordFrost => ThemePalette {
                bg_base: Color::Rgb(46, 52, 64),
                bg_panel: Color::Rgb(39, 44, 54),
                bg_highlight: Color::Rgb(59, 66, 82),
                border: Color::Rgb(76, 86, 106),
                border_focus: Color::Rgb(97, 110, 136),
                text: Color::Rgb(236, 239, 244),
                subtext: Color::Rgb(216, 222, 233),
                muted: Color::Rgb(97, 110, 136),
                brand: Color::Rgb(136, 192, 208),
                ai: Color::Rgb(129, 161, 193),
                dev: Color::Rgb(143, 188, 187),
                safe: Color::Rgb(163, 190, 140),
                warn: Color::Rgb(235, 203, 139),
                danger: Color::Rgb(191, 97, 106),
                frozen: Color::Rgb(136, 192, 208),
                pill_fg: Color::Rgb(36, 41, 51),
            },
        }
    }
}
