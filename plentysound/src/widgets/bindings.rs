use crate::protocol::WordMapping;
use crate::widgets::theme::Theme;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, StatefulWidget, Widget},
};

#[derive(Debug, Clone)]
pub struct WordBindingsListProps<'a> {
    /// List of word bindings to display (as (global_index, &WordMapping) tuples)
    pub bindings: &'a [(usize, &'a WordMapping)],
    /// Index of the currently selected binding (local to this list)
    pub selected: usize,
    /// Whether this widget has focus
    pub focused: bool,
}

/// Word bindings list widget with multi-line items (feature-gated)
///
/// Displays word-to-song bindings with hierarchical tree structure:
/// - Word name (top level, highlighted when selected)
/// - ├─ [In] source_description (indented)
/// - └─ [Out] output_description (indented)
///
/// Shows "No bindings" placeholder when empty.
///
/// # Example
///
/// ```
/// use plentysound::widgets::bindings::{WordBindingsList, WordBindingsListProps};
/// use plentysound::protocol::WordMapping;
/// use ratatui::Frame;
///
/// fn render(f: &mut Frame, bindings: &[(String, WordMapping)], selected: usize, focused: bool, area: ratatui::layout::Rect) {
///     let widget = WordBindingsList::new(WordBindingsListProps { bindings, selected, focused });
///     f.render_widget(&widget, area);
/// }
/// ```
pub struct WordBindingsList<'a> {
    props: WordBindingsListProps<'a>,
}

impl<'a> WordBindingsList<'a> {
    pub fn new(props: WordBindingsListProps<'a>) -> Self {
        Self { props }
    }
}

impl<'a> Widget for &WordBindingsList<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let border_style = Theme::border_style(self.props.focused);

        let block = Block::default()
            .title(" Word Bindings ")
            .borders(Borders::ALL)
            .border_style(border_style);

        if self.props.bindings.is_empty() {
            let inner = block.inner(area);
            block.render(area, buf);
            if inner.width > 0 && inner.height > 0 {
                let text = Paragraph::new(Line::from(Span::styled(
                    "No bindings",
                    Theme::detail_text(),
                )));
                text.render(inner, buf);
            }
            return;
        }

        let is_focused = self.props.focused;
        let items: Vec<ListItem> = self
            .props
            .bindings
            .iter()
            .enumerate()
            .map(|(i, (_global_idx, wm))| {
                let is_selected = is_focused
                    && i == self
                        .props
                        .selected
                        .min(self.props.bindings.len().saturating_sub(1));

                let word_style = if is_selected {
                    Theme::selected_item()
                } else {
                    Style::default().fg(Theme::STATUS_INFO)
                };

                let detail_style = if is_selected {
                    Style::default().fg(Theme::FOCUSED_BORDER)
                } else {
                    Theme::detail_text()
                };

                let line1 = Line::from(Span::styled(wm.word.clone(), word_style));

                let src = if wm.source_description.is_empty() {
                    "—"
                } else {
                    &wm.source_description
                };
                let out = if wm.output_description.is_empty() {
                    "—"
                } else {
                    &wm.output_description
                };

                let line2 = Line::from(Span::styled(format!("├─ [In] {}", src), detail_style));
                let line3 = Line::from(Span::styled(format!("└─ [Out] {}", out), detail_style));

                ListItem::new(vec![line1, line2, line3])
            })
            .collect();

        let mut state = ListState::default();
        let selected = self
            .props
            .selected
            .min(self.props.bindings.len().saturating_sub(1));
        state.select(Some(selected));

        let list = List::new(items)
            .block(block)
            .highlight_style(Theme::selected_item())
            .highlight_symbol("> ");

        StatefulWidget::render(list, area, buf, &mut state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_test_bindings() -> Vec<(usize, WordMapping)> {
        vec![
            (
                0,
                WordMapping {
                    word: "hello".to_string(),
                    song_name: "Song One".to_string(),
                    song_path: "/path/to/song1.mp3".to_string(),
                    source_description: "Test Microphone".to_string(),
                    output_description: "Test Speakers".to_string(),
                },
            ),
            (
                1,
                WordMapping {
                    word: "goodbye".to_string(),
                    song_name: "Song Two".to_string(),
                    song_path: "/path/to/song2.mp3".to_string(),
                    source_description: "Laptop Mic".to_string(),
                    output_description: "Headphones".to_string(),
                },
            ),
        ]
    }

    #[test]
    fn test_word_bindings_list_creation() {
        let bindings = make_test_bindings();
        let bindings_ref: Vec<(usize, &WordMapping)> = bindings.iter().map(|(i, wm)| (*i, wm)).collect();
        let widget = WordBindingsList::new(WordBindingsListProps {
            bindings: &bindings_ref,
            selected: 0,
            focused: true,
        });
        assert_eq!(widget.props.bindings.len(), 2);
        assert_eq!(widget.props.selected, 0);
    }

    #[test]
    fn test_word_bindings_list_renders() {
        let bindings = make_test_bindings();
        let bindings_ref: Vec<(usize, &WordMapping)> = bindings.iter().map(|(i, wm)| (*i, wm)).collect();
        let mut buffer = Buffer::empty(Rect::new(0, 0, 50, 15));
        let widget = WordBindingsList::new(WordBindingsListProps {
            bindings: &bindings_ref,
            selected: 1,
            focused: false,
        });
        widget.render(buffer.area, &mut buffer);
        // Should not panic
    }

    #[test]
    fn test_word_bindings_list_empty() {
        let bindings: Vec<(usize, &WordMapping)> = vec![];
        let mut buffer = Buffer::empty(Rect::new(0, 0, 50, 10));
        let widget = WordBindingsList::new(WordBindingsListProps {
            bindings: &bindings,
            selected: 0,
            focused: false,
        });
        widget.render(buffer.area, &mut buffer);
        // Should not panic and show "No bindings" message
    }

    #[test]
    fn test_word_bindings_list_with_empty_descriptions() {
        let binding = WordMapping {
            word: "test".to_string(),
            song_name: "Song".to_string(),
            song_path: "/path".to_string(),
            source_description: String::new(),
            output_description: String::new(),
        };
        let bindings_ref: Vec<(usize, &WordMapping)> = vec![(0, &binding)];
        let mut buffer = Buffer::empty(Rect::new(0, 0, 50, 10));
        let widget = WordBindingsList::new(WordBindingsListProps {
            bindings: &bindings_ref,
            selected: 0,
            focused: true,
        });
        widget.render(buffer.area, &mut buffer);
        // Should render with "—" for empty descriptions
    }
}
