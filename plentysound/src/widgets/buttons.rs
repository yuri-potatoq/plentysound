use crate::widgets::theme::Theme;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Widget},
};

#[cfg(feature = "transcriber")]
use crate::protocol::WordDetectorStatus;

#[derive(Debug, Clone)]
pub struct AddButtonProps {
    /// Whether this button has focus
    pub focused: bool,
}

/// Add Songs button widget
///
/// Displays a styled button for adding songs to the playlist.
/// The button text and color change based on focus state.
///
/// # Example
///
/// ```
/// use plentysound::widgets::buttons::{AddButton, AddButtonProps};
/// use ratatui::Frame;
///
/// fn render(f: &mut Frame, focused: bool, area: ratatui::layout::Rect) {
///     let widget = AddButton::new(AddButtonProps { focused });
///     f.render_widget(&widget, area);
/// }
/// ```
pub struct AddButton {
    props: AddButtonProps,
}

impl AddButton {
    pub fn new(props: AddButtonProps) -> Self {
        Self { props }
    }
}

impl Widget for &AddButton {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let border_style = Theme::border_style(self.props.focused);

        let text = if self.props.focused {
            Span::styled(" [ + Add Songs ] ", Theme::focused_button())
        } else {
            Span::styled(" [ + Add Songs ] ", Theme::normal_button())
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style);

        let paragraph = Paragraph::new(Line::from(text)).block(block);
        paragraph.render(area, buf);
        println!("did write on buffer!!!")
    }
}

#[cfg(feature = "transcriber")]
#[derive(Debug, Clone)]
pub struct WordDetectorButtonProps {
    /// Whether this button has focus
    pub focused: bool,
    /// Current status of the word detector
    pub status: WordDetectorStatus,
}

/// Word Detector button widget (feature-gated)
///
/// Displays a button that shows the current state of the word detector
/// with appropriate label and color based on the status.
///
/// # Example
///
/// ```
/// use plentysound::widgets::buttons::{WordDetectorButton, WordDetectorButtonProps};
/// use plentysound::protocol::WordDetectorStatus;
/// use ratatui::Frame;
///
/// fn render(f: &mut Frame, focused: bool, status: WordDetectorStatus, area: ratatui::layout::Rect) {
///     let widget = WordDetectorButton::new(WordDetectorButtonProps { focused, status });
///     f.render_widget(&widget, area);
/// }
/// ```
#[cfg(feature = "transcriber")]
pub struct WordDetectorButton {
    props: WordDetectorButtonProps,
}

#[cfg(feature = "transcriber")]
impl WordDetectorButton {
    pub fn new(props: WordDetectorButtonProps) -> Self {
        Self { props }
    }
}

#[cfg(feature = "transcriber")]
impl Widget for &WordDetectorButton {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let border_style = Theme::border_style(self.props.focused);

        let (label, color) = match &self.props.status {
            WordDetectorStatus::Unavailable => ("Enable Word Detector", Color::White),
            WordDetectorStatus::Downloading => ("Downloading Model...", Theme::STATUS_WARNING),
            WordDetectorStatus::DownloadFailed(_) => ("Download Failed (retry)", Theme::STATUS_ERROR),
            WordDetectorStatus::Ready => ("Word Detector", Color::White),
            WordDetectorStatus::Running => ("Word Detector [ON]", Theme::STATUS_SUCCESS),
        };

        let text_style = if self.props.focused {
            Style::default().fg(color).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(color)
        };

        let text = Span::styled(format!(" [ {} ] ", label), text_style);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style);

        let paragraph = Paragraph::new(Line::from(text)).block(block);
        paragraph.render(area, buf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_add_button_creation() {
        let widget = AddButton::new(AddButtonProps { focused: true });
        assert_eq!(widget.props.focused, true);
    }

    #[test]
    fn test_add_button_renders() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 20, 3));
        let widget = AddButton::new(AddButtonProps { focused: false });
        widget.render(buffer.area, &mut buffer);
        // Should not panic
    }

    #[cfg(feature = "transcriber")]
    #[test]
    fn test_word_detector_button_creation() {
        let widget = WordDetectorButton::new(WordDetectorButtonProps {
            focused: true,
            status: WordDetectorStatus::Ready,
        });
        assert_eq!(widget.props.focused, true);
    }

    #[cfg(feature = "transcriber")]
    #[test]
    fn test_word_detector_button_renders_all_states() {
        let states = vec![
            WordDetectorStatus::Unavailable,
            WordDetectorStatus::Downloading,
            WordDetectorStatus::DownloadFailed("error".to_string()),
            WordDetectorStatus::Ready,
            WordDetectorStatus::Running,
        ];

        for status in states {
            let mut buffer = Buffer::empty(Rect::new(0, 0, 30, 3));
            let widget = WordDetectorButton::new(WordDetectorButtonProps {
                focused: false,
                status: status.clone(),
            });
            widget.render(buffer.area, &mut buffer);
            // Should not panic for any state
        }
    }
}
