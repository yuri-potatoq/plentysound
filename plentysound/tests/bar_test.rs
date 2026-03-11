use plentysound::protocol::PlaybackInfo;
use plentysound::widgets::bars::{
    AudioFxBar, AudioFxBarProps, PlaybackProgressBar, VolumeBar, VolumeBarProps,
};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::Widget,
};
mod helpers;


#[test]
fn test_volume_bar_zero_unfocused() {
    setup_widget_test!(
        VolumeBar => VolumeBarProps { volume: 0.0, focused: false },
        (30, 3),
        [
            "┌ Volume ────────────────────┐",
            "│░░░░░░░░░░░░░0%░░░░░░░░░░░░░│",
            "└────────────────────────────┘",
        ],
        // Border + empty bar: all DarkGray
        Rect::new(0, 0, 30, 3), Style::new().dark_gray(),
        // "0%" label over empty area
        Rect::new(14, 1, 2, 1), Style::default().fg(Color::White).bg(Color::DarkGray),
        // Rest of empty bar after label
        Rect::new(16, 1, 13, 1), Style::new().dark_gray(),
    );
}

#[test]
fn test_volume_bar_half_focused() {
    setup_widget_test!(
        VolumeBar => VolumeBarProps { volume: 2.5, focused: true },
        (30, 3),
        [
            "┌ Volume ────────────────────┐",
            "│████████████250%░░░░░░░░░░░░│",
            "└────────────────────────────┘",
        ],
        // Border: Cyan (focused)
        Rect::new(0, 0, 30, 3), Style::new().cyan(),
        // Filled bar segments (green)
        Rect::new(1, 1, 12, 1), Style::new().green(),
        // "25" over filled area (black on green)
        Rect::new(13, 1, 2, 1), Style::default().fg(Color::Black).bg(Color::Green),
        // "0%" over empty area (white on dark gray)
        Rect::new(15, 1, 2, 1), Style::default().fg(Color::White).bg(Color::DarkGray),
        // Empty bar segments
        Rect::new(17, 1, 12, 1), Style::new().dark_gray(),
        // Right border
        Rect::new(29, 1, 1, 1), Style::new().cyan(),
    );
}

// ── AudioFxBar ──

#[test]
fn test_audio_fx_bar_zeros_unfocused() {
    setup_widget_test!(
        AudioFxBar => AudioFxBarProps { comfort_noise: 0.0, eq_mid_boost: 0.0, focused: false, selected: 0 },
        (40, 4),
        [
            "┌ Audio FX ────────────────────────────┐",
            "│Noise: ░░░░░░░░░░░░░░░░░░░░░░░░ 0.000 │",
            "│EQ Mid:░░░░░░░░░░░░░░░░░░░░░░░░░ 0.0x │",
            "└──────────────────────────────────────┘",
        ],
        // Border: DarkGray
        Rect::new(0, 0, 40, 4), Style::new().dark_gray(),
        // Row 1: "Noise: " label (White)
        Rect::new(1, 1, 7, 1), Style::new().white(),
        // Row 1: empty bar (DarkGray)
        Rect::new(8, 1, 24, 1), Style::new().dark_gray(),
        // Row 1: " 0.000" value (White)
        Rect::new(32, 1, 6, 1), Style::new().white(),
        // Row 1: padding space (Reset)
        Rect::new(38, 1, 1, 1), Style::reset(),
        // Row 1: right border (DarkGray)
        Rect::new(39, 1, 1, 1), Style::new().dark_gray(),
        // Row 2: "EQ Mid:" label (White)
        Rect::new(1, 2, 7, 1), Style::new().white(),
        // Row 2: empty bar (DarkGray)
        Rect::new(8, 2, 25, 1), Style::new().dark_gray(),
        // Row 2: " 0.0x" value (White)
        Rect::new(33, 2, 5, 1), Style::new().white(),
        // Row 2: padding space (Reset)
        Rect::new(38, 2, 1, 1), Style::reset(),
        // Row 2: right border (DarkGray)
        Rect::new(39, 2, 1, 1), Style::new().dark_gray(),
    );
}

// ── PlaybackProgressBar ──

#[test]
fn test_playback_progress_bar_start() {
    let info = PlaybackInfo {
        song_path: "/a.mp3".into(),
        song_name: "Test Song".into(),
        duration_seconds: 180.0,
        elapsed_seconds: 0.0,
        playback_id: 1,
    };
    let mut buffer = Buffer::empty(Rect::new(0, 0, 40, 1));
    let widget = &PlaybackProgressBar::new(&info);
    widget.render(buffer.area, &mut buffer);

    #[rustfmt::skip]
    let mut expected = Buffer::with_lines([
        "░░░░░░░Test Song [00:00 / 03:00]░░░░░░░░",
    ]);

    // Empty bar: DarkGray
    expected.set_style(Rect::new(0, 0, 40, 1), Style::new().dark_gray());
    // Label over empty area: White on Black
    expected.set_style(
        Rect::new(7, 0, 25, 1),
        Style::default().fg(Color::White).bg(Color::Black),
    );
    // Rest of empty bar after label
    expected.set_style(Rect::new(32, 0, 8, 1), Style::new().dark_gray());

    assert_eq!(buffer, expected);
}
