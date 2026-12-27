use ratatui::style::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    CyberNeon,
    TokyoNight,
    MatrixEmerald,
}

impl ThemeKind {
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "tokyo" | "tokyonight" | "tokyo-night" => Self::TokyoNight,
            "emerald" | "matrix" | "matrix-emerald" => Self::MatrixEmerald,
            _ => Self::CyberNeon,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::CyberNeon => Self::TokyoNight,
            Self::TokyoNight => Self::MatrixEmerald,
            Self::MatrixEmerald => Self::CyberNeon,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::CyberNeon => "Cyber Neon",
            Self::TokyoNight => "Tokyo Night",
            Self::MatrixEmerald => "Matrix Emerald",
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            Self::CyberNeon => ThemePalette {
                bg: Color::Rgb(11, 14, 23),
                surface: Color::Rgb(17, 24, 39),
                border: Color::Rgb(34, 211, 238),
                border_muted: Color::Rgb(51, 65, 85),
                text: Color::Rgb(226, 232, 240),
                muted: Color::Rgb(148, 163, 184),
                brand: Color::Rgb(0, 229, 255),
                ai_badge: Color::Rgb(232, 121, 249),
                dev_badge: Color::Rgb(52, 211, 153),
                safe: Color::Rgb(52, 211, 153),
                warn: Color::Rgb(251, 191, 36),
                danger: Color::Rgb(251, 113, 133),
                frozen: Color::Rgb(56, 189, 248),
                row_highlight: Color::Rgb(30, 41, 59),
            },
            Self::TokyoNight => ThemePalette {
                bg: Color::Rgb(26, 27, 38),
                surface: Color::Rgb(36, 40, 59),
                border: Color::Rgb(122, 162, 247),
                border_muted: Color::Rgb(65, 72, 104),
                text: Color::Rgb(192, 202, 245),
                muted: Color::Rgb(154, 165, 206),
                brand: Color::Rgb(125, 207, 255),
                ai_badge: Color::Rgb(187, 154, 247),
                dev_badge: Color::Rgb(158, 206, 106),
                safe: Color::Rgb(158, 206, 106),
                warn: Color::Rgb(224, 175, 104),
                danger: Color::Rgb(247, 118, 142),
                frozen: Color::Rgb(125, 207, 255),
                row_highlight: Color::Rgb(41, 46, 66),
            },
            Self::MatrixEmerald => ThemePalette {
                bg: Color::Rgb(7, 19, 14),
                surface: Color::Rgb(12, 31, 23),
                border: Color::Rgb(16, 185, 129),
                border_muted: Color::Rgb(20, 83, 45),
                text: Color::Rgb(209, 250, 229),
                muted: Color::Rgb(110, 231, 183),
                brand: Color::Rgb(52, 211, 153),
                ai_badge: Color::Rgb(167, 139, 250),
                dev_badge: Color::Rgb(52, 211, 153),
                safe: Color::Rgb(52, 211, 153),
                warn: Color::Rgb(245, 158, 11),
                danger: Color::Rgb(239, 68, 68),
                frozen: Color::Rgb(34, 211, 238),
                row_highlight: Color::Rgb(15, 46, 33),
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg: Color,
    pub surface: Color,
    pub border: Color,
    pub border_muted: Color,
    pub text: Color,
    pub muted: Color,
    pub brand: Color,
    pub ai_badge: Color,
    pub dev_badge: Color,
    pub safe: Color,
    pub warn: Color,
    pub danger: Color,
    pub frozen: Color,
    pub row_highlight: Color,
}
