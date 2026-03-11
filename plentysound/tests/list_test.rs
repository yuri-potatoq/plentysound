use plentysound::protocol::{SinkInfo, SongInfo};
use plentysound::widgets::lists::{SinkList, SinkListProps, SongList, SongListProps};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    widgets::Widget,
};

mod helpers;

#[test]
fn test_song_list_empty_unfocused() {
    let songs: Vec<SongInfo> = vec![];
    setup_widget_test!(
        SongList => SongListProps { songs: &songs, selected: 0, now_playing: None, active_song_names: vec![], focused: false },
        (20, 5),
        [
            "┌ Songs ───────────┐",
            "│                  │",
            "│                  │",
            "│                  │",
            "└──────────────────┘",
        ],
        // Border: DarkGray
        Rect::new(0, 0, 20, 5), Style::new().dark_gray(),
        // Inner rows: Reset
        Rect::new(1, 1, 18, 1), Style::reset(),
        Rect::new(19, 1, 1, 1), Style::new().dark_gray(),
        Rect::new(1, 2, 18, 1), Style::reset(),
        Rect::new(19, 2, 1, 1), Style::new().dark_gray(),
        Rect::new(1, 3, 18, 1), Style::reset(),
        Rect::new(19, 3, 1, 1), Style::new().dark_gray(),
    );
}

#[test]
fn test_song_list_with_songs_unfocused() {
    let songs = vec![
        SongInfo {
            path: "/a.mp3".into(),
            name: "Song A".into(),
        },
        SongInfo {
            path: "/b.mp3".into(),
            name: "Song B".into(),
        },
    ];
    setup_widget_test!(
        SongList => SongListProps { songs: &songs, selected: 0, now_playing: None, active_song_names: vec![], focused: false },
        (20, 5),
        [
            "┌ Songs ───────────┐",
            "│> Song A          │",
            "│  Song B          │",
            "│                  │",
            "└──────────────────┘",
        ],
        // Border: DarkGray
        Rect::new(0, 0, 20, 5), Style::new().dark_gray(),
        // Row 1: selected item (Yellow + Bold)
        Rect::new(1, 1, 18, 1), Style::new().yellow().add_modifier(Modifier::BOLD),
        Rect::new(19, 1, 1, 1), Style::new().dark_gray(),
        // Row 2: normal item (Reset)
        Rect::new(1, 2, 18, 1), Style::reset(),
        Rect::new(19, 2, 1, 1), Style::new().dark_gray(),
        // Row 3: empty (Reset)
        Rect::new(1, 3, 18, 1), Style::reset(),
    );
}

#[test]
fn test_sink_list_with_sinks_unfocused() {
    let sinks = vec![
        SinkInfo {
            id: 1,
            name: "sink1".into(),
            description: "Mic".into(),
            kind: "Input".into(),
        },
        SinkInfo {
            id: 2,
            name: "sink2".into(),
            description: "Speakers".into(),
            kind: "Output".into(),
        },
    ];
    setup_widget_test!(
        SinkList => SinkListProps { sinks: &sinks, selected: 0, focused: false },
        (30, 6),
        [
            "┌ PipeWire Devices ──────────┐",
            "│> [In] Mic \u{2713}                │",
            "│  [Out] Speakers            │",
            "│                            │",
            "│                            │",
            "└────────────────────────────┘",
        ],
        // Border: DarkGray
        Rect::new(0, 0, 30, 6), Style::new().dark_gray(),
        // Row 1: selected item (Yellow + Bold)
        Rect::new(1, 1, 28, 1), Style::new().yellow().add_modifier(Modifier::BOLD),
        Rect::new(29, 1, 1, 1), Style::new().dark_gray(),
        // Row 2: normal item (Reset)
        Rect::new(1, 2, 28, 1), Style::reset(),
        Rect::new(29, 2, 1, 1), Style::new().dark_gray(),
        // Row 3: empty (Reset)
        Rect::new(1, 3, 28, 1), Style::reset(),
        Rect::new(29, 3, 1, 1), Style::new().dark_gray(),
        // Row 4: empty (Reset)
        Rect::new(1, 4, 28, 1), Style::reset(),
        Rect::new(29, 4, 1, 1), Style::new().dark_gray(),
    );
}
