use plentysound::widgets::buttons::{AddButton, AddButtonProps};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    widgets::Widget,
};
mod helpers;

#[test]
fn test_no_focused_add_song_button() {
    setup_widget_test!(
        AddButton => AddButtonProps { focused: false },
        (20, 3),
        [
            "┌──────────────────┐",
            "│ [ + Add Songs ]  │",
            "└──────────────────┘",
        ],
        Rect::new(0, 0, 20, 3), Style::new().dark_gray(),
        Rect::new(1, 1, 17, 1), Style::new().white(),
        Rect::new(18, 1, 1, 1), Style::reset(),
    );
}

#[test]
fn test_focused_add_song_button() {
    setup_widget_test!(
        AddButton => AddButtonProps { focused: true },
        (20, 3),
        [
            "┌──────────────────┐",
            "│ [ + Add Songs ]  │",
            "└──────────────────┘",
        ],
        Rect::new(0, 0, 20, 3), Style::new().cyan(),
        Rect::new(1, 1, 17, 1), Style::new().green().add_modifier(Modifier::BOLD),
        Rect::new(18, 1, 1, 1), Style::reset(),
    );
}


