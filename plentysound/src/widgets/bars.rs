use crate::widgets::theme::Theme;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Widget},
};

#[derive(Debug, Clone)]
pub struct VolumeBarProps {
    /// Current volume level (0.0 - 5.0)
    pub volume: f32,
    /// Whether this widget has focus
    pub focused: bool,
}

/// Volume bar widget with percentage overlay
///
/// Displays a horizontal progress bar showing the current volume level
/// with a percentage label centered over the bar. Uses different colors
/// for filled (green) vs empty (gray) segments.
///
/// # Example
///
/// ```
/// use plentysound::widgets::bars::{VolumeBar, VolumeBarProps};
/// use ratatui::Frame;
///
/// fn render(f: &mut Frame, volume: f32, focused: bool, area: ratatui::layout::Rect) {
///     let widget = VolumeBar::new(VolumeBarProps { volume, focused });
///     f.render_widget(&widget, area);
/// }
/// ```
pub struct VolumeBar {
    props: VolumeBarProps,
}

impl VolumeBar {
    pub fn new(props: VolumeBarProps) -> Self {
        Self { props }
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.props.focused = focused;
        self
    }
}

impl Widget for &VolumeBar {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let border_style = Theme::border_style(self.props.focused);

        let block = Block::default()
            .title(" Volume ")
            .borders(Borders::ALL)
            .border_style(border_style);

        let inner = block.inner(area);
        block.render(area, buf);

        // Handle empty or too small inner area
        if inner.width == 0 || inner.height == 0 {
            return;
        }

        // Calculate bar fill ratio (volume ranges 0-5)
        let ratio = self.props.volume / 5.0;
        let filled = (ratio * inner.width as f32).round() as u16;
        let pct = (self.props.volume * 100.0).round() as u16;
        let label = format!("{}%", pct);

        // Calculate label position (centered)
        let label_start = inner.width.saturating_sub(label.len() as u16) / 2;
        let label_end = label_start + label.len() as u16;

        // Build spans with proper styling for filled/empty and label overlay
        let spans: Vec<Span> = (0..inner.width)
            .map(|i| {
                let in_label = i >= label_start && i < label_end;
                if in_label {
                    let label_idx = (i - label_start) as usize;
                    let label_char = &label[label_idx..label_idx + 1];
                    if i < filled {
                        // Label over filled area (green background)
                        Span::styled(
                            label_char,
                            Style::default().fg(Color::Black).bg(Color::Green),
                        )
                    } else {
                        // Label over empty area (dark gray background)
                        Span::styled(
                            label_char,
                            Style::default().fg(Color::White).bg(Color::DarkGray),
                        )
                    }
                } else if i < filled {
                    // Filled segment
                    Span::styled(
                        Theme::FILLED_CHAR.to_string(),
                        Theme::filled_bar(Theme::VOLUME_BAR_FILLED),
                    )
                } else {
                    // Empty segment
                    Span::styled(Theme::EMPTY_CHAR.to_string(), Theme::empty_bar())
                }
            })
            .collect();

        let line = Line::from(spans);
        let paragraph = Paragraph::new(line);
        paragraph.render(inner, buf);
    }
}

#[derive(Debug, Clone)]
pub struct AudioFxBarProps {
    /// Comfort noise level (0.0 - 0.05)
    pub comfort_noise: f32,
    /// EQ mid boost level (0.0 - 3.0)
    pub eq_mid_boost: f32,
    /// Whether this panel has focus
    pub focused: bool,
    /// Which control is selected (0 = noise, 1 = eq)
    pub selected: usize,
}

/// Audio FX panel widget with dual progress bars
///
/// Displays two labeled progress bars for audio effects controls:
/// - Comfort Noise (0.0 - 0.05)
/// - EQ Mid Boost (0.0 - 3.0)
///
/// The selected control is highlighted when the panel is focused.
///
/// # Example
///
/// ```
/// use plentysound::widgets::bars::{AudioFxBar, AudioFxBarProps};
/// use ratatui::Frame;
///
/// fn render(f: &mut Frame, noise: f32, eq: f32, focused: bool, selected: usize, area: ratatui::layout::Rect) {
///     let widget = AudioFxBar::new(AudioFxBarProps {
///         comfort_noise: noise,
///         eq_mid_boost: eq,
///         focused,
///         selected,
///     });
///     f.render_widget(&widget, area);
/// }
/// ```
pub struct AudioFxBar {
    props: AudioFxBarProps,
}

impl AudioFxBar {
    pub fn new(props: AudioFxBarProps) -> Self {
        Self { props }
    }
}

impl Widget for &AudioFxBar {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let border_style = Theme::border_style(self.props.focused);

        let block = Block::default()
            .title(" Audio FX ")
            .borders(Borders::ALL)
            .border_style(border_style);

        let inner = block.inner(area);
        block.render(area, buf);

        if inner.width == 0 || inner.height < 2 {
            return;
        }

        let controls: [((&str, f32, f32, String), bool); 2] = [
            (
                (
                    "Noise:",
                    self.props.comfort_noise,
                    0.05,
                    format!("{:.3}", self.props.comfort_noise),
                ),
                self.props.focused && self.props.selected == 0,
            ),
            (
                (
                    "EQ Mid:",
                    self.props.eq_mid_boost,
                    3.0,
                    format!("{:.1}x", self.props.eq_mid_boost),
                ),
                self.props.focused && self.props.selected == 1,
            ),
        ];

        for (idx, ((label, value, max, ref value_str), is_selected)) in controls.iter().enumerate()
        {
            let y = inner.y + idx as u16;
            if y >= inner.y + inner.height {
                break;
            }

            let label_width = 7u16;
            let value_label_width = value_str.len() as u16 + 1;
            let bar_width = inner
                .width
                .saturating_sub(label_width + value_label_width + 1);

            let label_style = if *is_selected {
                Style::default()
                    .fg(Theme::SELECTED_FG)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };
            let label_span = Span::styled(format!("{:<7}", label), label_style);

            let ratio = if *max > 0.0 { value / max } else { 0.0 };
            let filled = (ratio * bar_width as f32).round() as u16;

            let bar_spans: Vec<Span> = (0..bar_width)
                .map(|i| {
                    if i < filled {
                        Span::styled(
                            Theme::FILLED_CHAR.to_string(),
                            Theme::filled_bar(Theme::AUDIO_FX_BAR_FILLED),
                        )
                    } else {
                        Span::styled(Theme::EMPTY_CHAR.to_string(), Theme::empty_bar())
                    }
                })
                .collect();

            let val_span =
                Span::styled(format!(" {}", value_str), Style::default().fg(Color::White));

            let mut spans = vec![label_span];
            spans.extend(bar_spans);
            spans.push(val_span);

            let line = Line::from(spans);
            let row_area = Rect::new(inner.x, y, inner.width, 1);
            Paragraph::new(line).render(row_area, buf);
        }
    }
}

/// Playback progress bar widget
///
/// Displays a progress bar for currently playing audio with song name,
/// elapsed time, total duration, and visual progress percentage.
///
/// # Example
///
/// ```
/// use plentysound::widgets::bars::PlaybackProgressBar;
/// use plentysound::protocol::PlaybackInfo;
/// use ratatui::Frame;
///
/// fn render(f: &mut Frame, playback_info: &PlaybackInfo, area: ratatui::layout::Rect) {
///     let widget = PlaybackProgressBar::new(playback_info);
///     f.render_widget(&widget, area);
/// }
/// ```
pub struct PlaybackProgressBar<'a> {
    pub playback_info: &'a crate::protocol::PlaybackInfo,
}

impl<'a> PlaybackProgressBar<'a> {
    pub fn new(playback_info: &'a crate::protocol::PlaybackInfo) -> Self {
        Self { playback_info }
    }
}

impl<'a> Widget for &PlaybackProgressBar<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width == 0 || area.height == 0 {
            return;
        }

        let progress = if self.playback_info.duration_seconds > 0.0 {
            (self.playback_info.elapsed_seconds / self.playback_info.duration_seconds)
                .clamp(0.0, 1.0)
        } else {
            0.0
        };

        let elapsed_min = (self.playback_info.elapsed_seconds / 60.0) as u32;
        let elapsed_sec = (self.playback_info.elapsed_seconds % 60.0) as u32;
        let total_min = (self.playback_info.duration_seconds / 60.0) as u32;
        let total_sec = (self.playback_info.duration_seconds % 60.0) as u32;

        let time_str = format!(
            "{:02}:{:02} / {:02}:{:02}",
            elapsed_min, elapsed_sec, total_min, total_sec
        );

        // Calculate available width for song name
        let time_width = time_str.len() as u16;
        let song_max_width = area.width.saturating_sub(time_width + 3); // 3 for spacing
        let song_name = if self.playback_info.song_name.len() as u16 > song_max_width {
            format!(
                "{}...",
                &self.playback_info.song_name[..song_max_width.saturating_sub(3) as usize]
            )
        } else {
            self.playback_info.song_name.clone()
        };

        // Build the progress bar
        let filled_width = (progress * area.width as f32).round() as u16;

        let spans: Vec<Span> = (0..area.width)
            .map(|i| {
                if i < filled_width {
                    Span::styled(
                        Theme::FILLED_CHAR.to_string(),
                        Style::default().fg(Color::Cyan).bg(Color::DarkGray),
                    )
                } else {
                    Span::styled(
                        Theme::EMPTY_CHAR.to_string(),
                        Style::default().fg(Color::DarkGray),
                    )
                }
            })
            .collect();

        let line = Line::from(spans);
        Paragraph::new(line).render(area, buf);

        // Overlay the label (song name + time) in the center
        let label = format!("{} [{}]", song_name, time_str);
        let label_width = label.len() as u16;
        if label_width <= area.width {
            let label_x = area.x + (area.width.saturating_sub(label_width)) / 2;
            let label_area = Rect::new(label_x, area.y, label_width.min(area.width), 1);

            // Determine label style based on progress position
            let label_spans: Vec<Span> = label
                .chars()
                .enumerate()
                .map(|(idx, ch)| {
                    let abs_x = label_x + idx as u16;
                    if abs_x < area.x + filled_width {
                        // Over filled area - bright text on filled background
                        Span::styled(
                            ch.to_string(),
                            Style::default().fg(Color::Black).bg(Color::Cyan),
                        )
                    } else {
                        // Over empty area - dim text
                        Span::styled(
                            ch.to_string(),
                            Style::default().fg(Color::White).bg(Color::Black),
                        )
                    }
                })
                .collect();

            let label_line = Line::from(label_spans);
            Paragraph::new(label_line).render(label_area, buf);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_volume_bar_creation() {
        let widget = VolumeBar::new(VolumeBarProps {
            volume: 2.5,
            focused: true,
        });
        assert_eq!(widget.props.volume, 2.5);
        assert_eq!(widget.props.focused, true);
    }

    #[test]
    fn test_volume_bar_builder() {
        let widget = VolumeBar::new(VolumeBarProps {
            volume: 3.0,
            focused: false,
        })
        .focused(true);
        assert_eq!(widget.props.focused, true);
    }

    #[test]
    fn test_volume_bar_renders() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 30, 3));
        let widget = VolumeBar::new(VolumeBarProps {
            volume: 2.5,
            focused: true,
        });
        widget.render(buffer.area, &mut buffer);

        // Just verify it doesn't panic and renders something
        // More detailed rendering tests would check specific cell contents
    }

    #[test]
    fn test_volume_bar_empty_area() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 2, 2));
        let widget = VolumeBar::new(VolumeBarProps {
            volume: 2.5,
            focused: false,
        });
        // Should not panic with small area
        widget.render(buffer.area, &mut buffer);
    }

    #[test]
    fn test_audio_fx_bar_creation() {
        let widget = AudioFxBar::new(AudioFxBarProps {
            comfort_noise: 0.025,
            eq_mid_boost: 1.5,
            focused: true,
            selected: 0,
        });
        assert_eq!(widget.props.comfort_noise, 0.025);
        assert_eq!(widget.props.eq_mid_boost, 1.5);
    }

    #[test]
    fn test_audio_fx_bar_renders() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 5));
        let widget = AudioFxBar::new(AudioFxBarProps {
            comfort_noise: 0.025,
            eq_mid_boost: 1.5,
            focused: true,
            selected: 1,
        });
        widget.render(buffer.area, &mut buffer);
        // Should not panic
    }

    #[test]
    fn test_audio_fx_bar_small_area() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 5, 2));
        let widget = AudioFxBar::new(AudioFxBarProps {
            comfort_noise: 0.01,
            eq_mid_boost: 2.0,
            focused: false,
            selected: 0,
        });
        // Should not panic with small area
        widget.render(buffer.area, &mut buffer);
    }
}
