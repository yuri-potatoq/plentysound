use ratatui::style::{Color, Modifier, Style};

pub struct Theme;

impl Theme {
    // Border colors
    pub const FOCUSED_BORDER: Color = Color::Cyan;
    pub const UNFOCUSED_BORDER: Color = Color::DarkGray;
    pub const MODAL_BORDER: Color = Color::Magenta;

    pub const SELECTED_FG: Color = Color::Yellow;
    pub const SELECTED_BG: Color = Color::Reset;

    pub const VOLUME_BAR_FILLED: Color = Color::Green;
    pub const VOLUME_BAR_EMPTY: Color = Color::DarkGray;
    pub const AUDIO_FX_BAR_FILLED: Color = Color::Magenta;
    pub const AUDIO_FX_BAR_EMPTY: Color = Color::DarkGray;

    pub const BUTTON_FOCUSED: Color = Color::Green;
    pub const BUTTON_NORMAL: Color = Color::White;

    pub const STATUS_ERROR: Color = Color::Red;
    pub const STATUS_WARNING: Color = Color::Yellow;
    pub const STATUS_SUCCESS: Color = Color::Green;
    pub const STATUS_INFO: Color = Color::White;

    pub const DIRECTORY_COLOR: Color = Color::Blue;
    pub const TOOLTIP_FG: Color = Color::Yellow;
    pub const TOOLTIP_BG: Color = Color::DarkGray;
    pub const DETAIL_TEXT: Color = Color::DarkGray;

    pub const FILLED_CHAR: char = '\u{2588}'; // █
    pub const EMPTY_CHAR: char = '\u{2591}'; // ░

    pub const CHECKMARK: &'static str = "\u{2713}"; // ✓
    pub const PLAY_INDICATOR: &'static str = "\u{25b6}"; // ▶
    pub const STOP_INDICATOR: &'static str = "\u{25a0}"; // ■
    pub const PARENT_DIR: &'static str = "\u{2b11}"; // ⬑
    pub const FOLDER_EMOJI: &'static str = "\u{1f4c1}"; // 📁

    /// Get border style based on focus state
    pub fn border_style(focused: bool) -> Style {
        if focused {
            Style::default().fg(Self::FOCUSED_BORDER)
        } else {
            Style::default().fg(Self::UNFOCUSED_BORDER)
        }
    }

    /// Get selection/highlight style for list items
    pub fn selected_item() -> Style {
        Style::default()
            .fg(Self::SELECTED_FG)
            .add_modifier(Modifier::BOLD)
    }

    /// Get style for focused button text
    pub fn focused_button() -> Style {
        Style::default()
            .fg(Self::BUTTON_FOCUSED)
            .add_modifier(Modifier::BOLD)
    }

    /// Get style for normal button text
    pub fn normal_button() -> Style {
        Style::default().fg(Self::BUTTON_NORMAL)
    }

    /// Get style for tooltip overlay
    pub fn tooltip() -> Style {
        Style::default()
            .fg(Self::TOOLTIP_FG)
            .bg(Self::TOOLTIP_BG)
    }

    /// Get style for filled progress bar segment
    pub fn filled_bar(color: Color) -> Style {
        Style::default().fg(color)
    }

    /// Get style for empty progress bar segment
    pub fn empty_bar() -> Style {
        Style::default().fg(Self::AUDIO_FX_BAR_EMPTY)
    }

    /// Get style for directory entries in file browser
    pub fn directory_style() -> Style {
        Style::default().fg(Self::DIRECTORY_COLOR)
    }

    /// Get style for detail text (secondary information)
    pub fn detail_text() -> Style {
        Style::default().fg(Self::DETAIL_TEXT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_border_styles() {
        let focused = Theme::border_style(true);
        let unfocused = Theme::border_style(false);

        assert_eq!(focused.fg, Some(Theme::FOCUSED_BORDER));
        assert_eq!(unfocused.fg, Some(Theme::UNFOCUSED_BORDER));
    }

    #[test]
    fn test_selected_item_has_bold() {
        let style = Theme::selected_item();
        assert_eq!(style.fg, Some(Theme::SELECTED_FG));
        assert!(style.add_modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn test_constants_defined() {
        assert_eq!(Theme::FILLED_CHAR, '█');
        assert_eq!(Theme::EMPTY_CHAR, '░');
        assert_eq!(Theme::CHECKMARK, "✓");
        assert_eq!(Theme::PLAY_INDICATOR, "▶");
    }
}
