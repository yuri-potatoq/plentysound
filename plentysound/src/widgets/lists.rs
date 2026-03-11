use crate::protocol::{SinkInfo, SongInfo};
use crate::widgets::{theme::Theme, utils::truncate_with_ellipsis};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, StatefulWidget, Widget},
    Frame,
};

#[derive(Debug, Clone)]
pub struct SinkListProps<'a> {
    /// List of sinks to display
    pub sinks: &'a [SinkInfo],
    /// Index of the currently selected sink
    pub selected: usize,
    /// Whether this widget has focus
    pub focused: bool,
}

/// Sink list widget with Input/Output prefixes and checkmarks
///
/// Displays a list of audio sinks (inputs/outputs) with:
/// - [In] or [Out] prefix based on sink kind
/// - Checkmark (✓) for the selected sink
/// - Truncation with ellipsis for long names
/// - Tooltip overlay showing full name when focused and truncated
///
/// # Example
///
/// ```
/// use plentysound::widgets::lists::{SinkList, SinkListProps};
/// use plentysound::protocol::SinkInfo;
/// use ratatui::Frame;
///
/// fn render(f: &mut Frame, sinks: &[SinkInfo], selected: usize, focused: bool, area: ratatui::layout::Rect) {
///     let widget = SinkList::new(SinkListProps { sinks, selected, focused });
///     f.render_widget(&widget, area);
/// }
/// ```
pub struct SinkList<'a> {
    props: SinkListProps<'a>,
}

impl<'a> SinkList<'a> {
    pub fn new(props: SinkListProps<'a>) -> Self {
        Self { props }
    }

    /// Render the widget with tooltip support
    ///
    /// This method renders both the list and optional tooltip overlay.
    /// Use this when rendering to a Frame to get full functionality.
    pub fn render_with_tooltip(&self, f: &mut Frame, area: Rect) {
        let border_style = Theme::border_style(self.props.focused);

        let block = Block::default()
            .title(" PipeWire Devices ")
            .borders(Borders::ALL)
            .border_style(border_style);

        let max_width = (area.width as usize).saturating_sub(4);

        let items: Vec<ListItem> = self
            .props
            .sinks
            .iter()
            .enumerate()
            .map(|(i, sink)| {
                let prefix = if sink.kind == "Input" {
                    "[In] "
                } else {
                    "[Out] "
                };
                let marker = if i == self.props.selected {
                    format!(" {}", Theme::CHECKMARK)
                } else {
                    String::new()
                };
                let full = format!("{}{}{}", prefix, sink.description, marker);
                let text = truncate_with_ellipsis(&full, max_width);
                ListItem::new(text)
            })
            .collect();

        let mut state = ListState::default();
        if !self.props.sinks.is_empty() {
            state.select(Some(self.props.selected));
        }

        let list = List::new(items)
            .block(block)
            .highlight_style(Theme::selected_item())
            .highlight_symbol("> ");

        f.render_stateful_widget(list, area, &mut state);

        // Show tooltip when focused and name is truncated
        if self.props.focused && !self.props.sinks.is_empty() {
            let sink = &self.props.sinks[self.props.selected];
            let prefix = if sink.kind == "Input" {
                "[In] "
            } else {
                "[Out] "
            };
            let full_name = format!("{}{}", prefix, sink.description);

            if full_name.len() > max_width {
                let tooltip_y = area.y + 1 + self.props.selected as u16;
                if tooltip_y < area.y + area.height.saturating_sub(1) {
                    let tooltip_width =
                        (full_name.len() as u16 + 2).min(f.area().width.saturating_sub(area.x));
                    let tooltip_area = Rect::new(area.x, tooltip_y, tooltip_width, 1);
                    f.render_widget(Clear, tooltip_area);
                    let tooltip = Paragraph::new(Line::from(Span::styled(
                        format!(" {} ", full_name),
                        Theme::tooltip(),
                    )));
                    f.render_widget(tooltip, tooltip_area);
                }
            }
        }
    }
}

impl<'a> Widget for &SinkList<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let border_style = Theme::border_style(self.props.focused);

        let block = Block::default()
            .title(" PipeWire Devices ")
            .borders(Borders::ALL)
            .border_style(border_style);

        let max_width = (area.width as usize).saturating_sub(4);

        let items: Vec<ListItem> = self
            .props
            .sinks
            .iter()
            .enumerate()
            .map(|(i, sink)| {
                let prefix = if sink.kind == "Input" {
                    "[In] "
                } else {
                    "[Out] "
                };
                let marker = if i == self.props.selected {
                    format!(" {}", Theme::CHECKMARK)
                } else {
                    String::new()
                };
                let full = format!("{}{}{}", prefix, sink.description, marker);
                let text = truncate_with_ellipsis(&full, max_width);
                ListItem::new(text)
            })
            .collect();

        let mut state = ListState::default();
        if !self.props.sinks.is_empty() {
            state.select(Some(self.props.selected));
        }

        let list = List::new(items)
            .block(block)
            .highlight_style(Theme::selected_item())
            .highlight_symbol("> ");

        StatefulWidget::render(list, area, buf, &mut state);
    }
}

/// Props for SongList widget
#[derive(Debug, Clone)]
pub struct SongListProps<'a> {
    /// List of songs to display
    pub songs: &'a [SongInfo],
    /// Index of the currently selected song
    pub selected: usize,
    /// Name of the currently playing song (if any)
    pub now_playing: Option<&'a str>,
    /// Names of songs with active playbacks
    pub active_song_names: Vec<&'a str>,
    /// Whether this widget has focus
    pub focused: bool,
}

/// Song list widget with play indicator
///
/// Displays a list of songs with a play indicator (▶) for the currently
/// playing song. Handles empty state gracefully.
///
/// # Example
///
/// ```
/// use plentysound::widgets::lists::{SongList, SongListProps};
/// use plentysound::protocol::SongInfo;
/// use ratatui::Frame;
///
/// fn render(f: &mut Frame, songs: &[SongInfo], selected: usize, now_playing: Option<&str>, focused: bool, area: ratatui::layout::Rect) {
///     let widget = SongList::new(SongListProps { songs, selected, now_playing, active_song_names: vec![], focused });
///     f.render_widget(&widget, area);
/// }
/// ```
pub struct SongList<'a> {
    props: SongListProps<'a>,
}

impl<'a> SongList<'a> {
    /// Create a new SongList widget
    pub fn new(props: SongListProps<'a>) -> Self {
        Self { props }
    }
}

impl<'a> Widget for &SongList<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let border_style = Theme::border_style(self.props.focused);

        let block = Block::default()
            .title(" Songs ")
            .borders(Borders::ALL)
            .border_style(border_style);

        let items: Vec<ListItem> = self
            .props
            .songs
            .iter()
            .map(|song| {
                let is_active = self
                    .props
                    .active_song_names
                    .iter()
                    .any(|&n| n == song.name);
                let text = if is_active {
                    format!(
                        "{} {}  [{}]",
                        Theme::PLAY_INDICATOR,
                        song.name,
                        Theme::STOP_INDICATOR
                    )
                } else {
                    song.name.clone()
                };
                ListItem::new(text)
            })
            .collect();

        let mut state = ListState::default();
        if !self.props.songs.is_empty() {
            state.select(Some(self.props.selected));
        }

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

    fn make_test_sinks() -> Vec<SinkInfo> {
        vec![
            SinkInfo {
                id: 1,
                name: "sink1".to_string(),
                description: "Test Microphone".to_string(),
                kind: "Input".to_string(),
            },
            SinkInfo {
                id: 2,
                name: "sink2".to_string(),
                description: "Test Speakers".to_string(),
                kind: "Output".to_string(),
            },
        ]
    }

    fn make_test_songs() -> Vec<SongInfo> {
        vec![
            SongInfo {
                path: "/path/to/song1.mp3".to_string(),
                name: "Song One".to_string(),
            },
            SongInfo {
                path: "/path/to/song2.mp3".to_string(),
                name: "Song Two".to_string(),
            },
        ]
    }

    #[test]
    fn test_sink_list_creation() {
        let sinks = make_test_sinks();
        let widget = SinkList::new(SinkListProps {
            sinks: &sinks,
            selected: 0,
            focused: true,
        });
        assert_eq!(widget.props.sinks.len(), 2);
        assert_eq!(widget.props.selected, 0);
    }

    #[test]
    fn test_sink_list_renders() {
        let sinks = make_test_sinks();
        let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 10));
        let widget = SinkList::new(SinkListProps {
            sinks: &sinks,
            selected: 1,
            focused: false,
        });
        widget.render(buffer.area, &mut buffer);
        // Should not panic
    }

    #[test]
    fn test_sink_list_empty() {
        let sinks = vec![];
        let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 10));
        let widget = SinkList::new(SinkListProps {
            sinks: &sinks,
            selected: 0,
            focused: false,
        });
        widget.render(buffer.area, &mut buffer);
        // Should not panic with empty list
    }

    #[test]
    fn test_song_list_creation() {
        let songs = make_test_songs();
        let widget = SongList::new(SongListProps {
            songs: &songs,
            selected: 0,
            now_playing: Some("Song One"),
            active_song_names: vec!["Song One"],
            focused: true,
        });
        assert_eq!(widget.props.songs.len(), 2);
    }

    #[test]
    fn test_song_list_renders() {
        let songs = make_test_songs();
        let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 10));
        let widget = SongList::new(SongListProps {
            songs: &songs,
            selected: 0,
            now_playing: None,
            active_song_names: vec![],
            focused: false,
        });
        widget.render(buffer.area, &mut buffer);
        // Should not panic
    }

    #[test]
    fn test_song_list_with_playing() {
        let songs = make_test_songs();
        let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 10));
        let widget = SongList::new(SongListProps {
            songs: &songs,
            selected: 1,
            now_playing: Some("Song Two"),
            active_song_names: vec!["Song Two"],
            focused: true,
        });
        widget.render(buffer.area, &mut buffer);
        // Should not panic
    }

    #[test]
    fn test_song_list_empty() {
        let songs = vec![];
        let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 10));
        let widget = SongList::new(SongListProps {
            songs: &songs,
            selected: 0,
            now_playing: None,
            active_song_names: vec![],
            focused: false,
        });
        widget.render(buffer.area, &mut buffer);
        // Should not panic with empty list
    }
}
