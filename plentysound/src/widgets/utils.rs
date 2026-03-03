use ratatui::layout::{Constraint, Direction, Layout, Rect};

/// Truncates a string to fit within max_width, adding ellipsis if needed
///
/// # Examples
///
/// ```
/// use plentysound::widgets::utils::truncate_with_ellipsis;
///
/// assert_eq!(truncate_with_ellipsis("Hello World", 20), "Hello World");
/// assert_eq!(truncate_with_ellipsis("Hello World", 8), "Hello...");
/// assert_eq!(truncate_with_ellipsis("Hi", 2), "Hi");
/// ```
pub fn truncate_with_ellipsis(s: &str, max_width: usize) -> String {
    if s.len() <= max_width {
        s.to_string()
    } else if max_width <= 3 {
        s.chars().take(max_width).collect()
    } else {
        let mut truncated: String = s.chars().take(max_width - 3).collect();
        truncated.push_str("...");
        truncated
    }
}

/// Creates a centered rectangle within the given area
///
/// # Arguments
///
/// * `percent_x` - Width as percentage of parent (0-100)
/// * `percent_y` - Height as percentage of parent (0-100)
/// * `r` - Parent rectangle to center within
///
/// # Examples
///
/// Used for modal dialogs and overlays that should be centered on screen.
///
/// ```
/// use plentysound::widgets::utils::centered_rect;
/// use ratatui::layout::Rect;
///
/// let parent = Rect::new(0, 0, 100, 100);
/// let modal = centered_rect(50, 50, parent);
/// // modal will be 50x50 centered in parent
/// ```
pub fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_truncate_no_change() {
        assert_eq!(truncate_with_ellipsis("Hello", 10), "Hello");
        assert_eq!(truncate_with_ellipsis("Test", 4), "Test");
    }

    #[test]
    fn test_truncate_with_ellipsis() {
        assert_eq!(truncate_with_ellipsis("Hello World!", 8), "Hello...");
        assert_eq!(truncate_with_ellipsis("1234567890", 7), "1234...");
    }

    #[test]
    fn test_truncate_very_short() {
        assert_eq!(truncate_with_ellipsis("Hello", 2), "He");
        assert_eq!(truncate_with_ellipsis("Hello", 3), "Hel");
    }

    #[test]
    fn test_centered_rect_dimensions() {
        let parent = Rect::new(0, 0, 100, 100);
        let centered = centered_rect(50, 50, parent);

        // Should be roughly 50x50 (exact values depend on rounding)
        assert!(centered.width >= 48 && centered.width <= 52);
        assert!(centered.height >= 48 && centered.height <= 52);

        // Should be centered (with some tolerance for rounding)
        let x_margin = centered.x;
        let y_margin = centered.y;
        assert!(x_margin >= 23 && x_margin <= 27);
        assert!(y_margin >= 23 && y_margin <= 27);
    }
}
