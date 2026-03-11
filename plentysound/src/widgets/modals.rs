use crate::filebrowser::FileBrowser;
use crate::protocol::SinkInfo;
use crate::widgets::{theme::Theme, utils::centered_rect};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, StatefulWidget, Widget},
    Frame,
};

#[cfg(feature = "transcriber")]
use crate::textinput::TextInput;

#[derive(Debug)]
pub struct FileBrowserModalProps<'a> {
    /// File browser state
    pub browser: &'a FileBrowser,
}

/// File browser modal widget
///
/// Displays a centered modal overlay with file browser interface showing
/// current directory, files, and folders with navigation support.
///
/// # Example
///
/// ```
/// use plentysound::widgets::modals::{FileBrowserModal, FileBrowserModalProps};
/// use plentysound::filebrowser::FileBrowser;
/// use ratatui::Frame;
///
/// fn render(f: &mut Frame, browser: &FileBrowser, area: ratatui::layout::Rect) {
///     let widget = FileBrowserModal::new(FileBrowserModalProps { browser });
///     widget.render_with_overlay(f, area);
/// }
/// ```
pub struct FileBrowserModal<'a> {
    props: FileBrowserModalProps<'a>,
}

impl<'a> FileBrowserModal<'a> {
    pub fn new(props: FileBrowserModalProps<'a>) -> Self {
        Self { props }
    }

    /// Render the modal with overlay clearing
    ///
    /// This method handles the Clear widget for the overlay, so it needs
    /// access to the Frame. Use this for proper modal rendering.
    pub fn render_with_overlay(&self, f: &mut Frame, area: Rect) {
        let popup_area = centered_rect(60, 70, area);
        f.render_widget(Clear, popup_area);

        let title = format!(" {} ", self.props.browser.current_dir.display());
        let block = Block::default()
            .title(title)
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Theme::MODAL_BORDER));

        let items: Vec<ListItem> = self
            .props
            .browser
            .entries
            .iter()
            .map(|entry| {
                if entry.name == ".." {
                    ListItem::new(format!("{} ..", Theme::PARENT_DIR))
                        .style(Theme::directory_style())
                } else if entry.is_dir {
                    ListItem::new(format!("{} {}/", Theme::FOLDER_EMOJI, entry.name))
                        .style(Theme::directory_style())
                } else {
                    ListItem::new(format!("  {}", entry.name))
                }
            })
            .collect();

        let mut state = ListState::default();
        if !self.props.browser.entries.is_empty() {
            state.select(Some(self.props.browser.selected));
        }

        let list = List::new(items)
            .block(block)
            .highlight_style(Theme::selected_item())
            .highlight_symbol("> ");

        f.render_stateful_widget(list, popup_area, &mut state);
    }
}

#[cfg(feature = "transcriber")]
#[derive(Debug)]
pub struct ListPickerModalProps<'a> {
    /// Modal title
    pub title: &'a str,
    /// List items to display
    pub items: Vec<String>,
    /// Index of selected item
    pub selected: usize,
}

/// List picker modal widget (feature-gated)
///
/// Displays a centered modal with a selectable list of items.
/// Used for source selection, output selection, and song picking.
///
/// # Example
///
/// ```
/// use plentysound::widgets::modals::{ListPickerModal, ListPickerModalProps};
/// use ratatui::Frame;
///
/// fn render(f: &mut Frame, title: &str, items: Vec<String>, selected: usize, area: ratatui::layout::Rect) {
///     let widget = ListPickerModal::new(ListPickerModalProps { title, items, selected });
///     widget.render_with_overlay(f, area);
/// }
/// ```
#[cfg(feature = "transcriber")]
pub struct ListPickerModal<'a> {
    props: ListPickerModalProps<'a>,
}

#[cfg(feature = "transcriber")]
impl<'a> ListPickerModal<'a> {
    pub fn new(props: ListPickerModalProps<'a>) -> Self {
        Self { props }
    }

    pub fn render_with_overlay(&self, f: &mut Frame, area: Rect) {
        let popup_area = centered_rect(50, 50, area);
        f.render_widget(Clear, popup_area);

        let block = Block::default()
            .title(format!(" {} ", self.props.title))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Theme::MODAL_BORDER));

        let items: Vec<ListItem> = self
            .props
            .items
            .iter()
            .map(|item| ListItem::new(format!("  {}", item)))
            .collect();

        let mut state = ListState::default();
        if !items.is_empty() {
            state.select(Some(
                self.props.selected.min(items.len().saturating_sub(1)),
            ));
        }

        let list = List::new(items)
            .block(block)
            .highlight_style(Theme::selected_item())
            .highlight_symbol("> ");

        f.render_stateful_widget(list, popup_area, &mut state);
    }
}

#[cfg(feature = "transcriber")]
#[derive(Debug)]
pub struct TextInputModalProps<'a> {
    /// Modal title
    pub title: &'a str,
    /// Text input state
    pub input: &'a TextInput,
    /// Optional hint text to display at bottom
    pub hint: Option<&'a str>,
}

/// Text input modal widget (feature-gated)
///
/// Displays a centered modal with text input field and optional hint.
/// Used for entering words in the word detector.
///
/// # Example
///
/// ```
/// use plentysound::widgets::modals::{TextInputModal, TextInputModalProps};
/// use plentysound::textinput::TextInput;
/// use ratatui::Frame;
///
/// fn render(f: &mut Frame, title: &str, input: &TextInput, hint: Option<&str>, area: ratatui::layout::Rect) {
///     let widget = TextInputModal::new(TextInputModalProps { title, input, hint });
///     widget.render_with_overlay(f, area);
/// }
/// ```
#[cfg(feature = "transcriber")]
pub struct TextInputModal<'a> {
    props: TextInputModalProps<'a>,
}

#[cfg(feature = "transcriber")]
impl<'a> TextInputModal<'a> {
    pub fn new(props: TextInputModalProps<'a>) -> Self {
        Self { props }
    }

    pub fn render_with_overlay(&self, f: &mut Frame, area: Rect) {
        let popup_area = centered_rect(40, 20, area);
        // Ensure minimum height of 5
        let popup_area = Rect {
            height: popup_area.height.max(5),
            ..popup_area
        };
        f.render_widget(Clear, popup_area);

        let block = Block::default()
            .title(format!(" {} ", self.props.title))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Theme::MODAL_BORDER));

        let inner = block.inner(popup_area);
        f.render_widget(block, popup_area);

        if inner.width > 0 && inner.height > 0 {
            let text = format!("> {}_", self.props.input.as_str());
            let paragraph = Paragraph::new(Line::from(Span::styled(
                text,
                Style::default().fg(Theme::STATUS_INFO),
            )));
            f.render_widget(paragraph, Rect::new(inner.x, inner.y + 1, inner.width, 1));

            if let Some(hint) = self.props.hint {
                let hint_para = Paragraph::new(Line::from(Span::styled(
                    hint,
                    Theme::detail_text(),
                )));
                if inner.height > 2 {
                    f.render_widget(
                        hint_para,
                        Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[cfg(feature = "transcriber")]
    #[test]
    fn test_list_picker_modal_creation() {
        let props = ListPickerModalProps {
            title: "Test Modal",
            items: vec!["Item 1".to_string(), "Item 2".to_string()],
            selected: 0,
        };
        let widget = ListPickerModal::new(props);
        assert_eq!(widget.props.title, "Test Modal");
        assert_eq!(widget.props.items.len(), 2);
    }

    #[cfg(feature = "transcriber")]
    #[test]
    fn test_text_input_modal_creation() {
        let input = TextInput::new();
        let props = TextInputModalProps {
            title: "Enter Text",
            input: &input,
            hint: Some("Type something"),
        };
        let widget = TextInputModal::new(props);
        assert_eq!(widget.props.title, "Enter Text");
    }
}
