use plentysound::client::ClientAppState;
use plentysound::daemon_state::{DaemonCoreState, SideEffect, Song};
use plentysound::pipewire::{DeviceKind, PwSink};
use plentysound::protocol::{DaemonEvent, DaemonState, SinkInfo, SongInfo};
use plentysound::protocol::ClientCommand;
use plentysound::ui::interaction::InteractionManager;
use std::path::PathBuf;

fn make_client(daemon_state: DaemonState) -> ClientAppState {
    ClientAppState {
        daemon_state,
        focus: plentysound::client::Panel::Sinks,
        selected_fx: 0,
        file_browser: None,
        should_quit: false,
        status_message: None,
        #[cfg(feature = "transcriber")]
        transcriber_overlay: None,
        #[cfg(feature = "transcriber")]
        detector_source_node: None,
        #[cfg(feature = "transcriber")]
        detector_source_description: None,
        #[cfg(feature = "transcriber")]
        detector_output_description: None,
        #[cfg(feature = "transcriber")]
        selected_word_binding: 0,
        interaction: InteractionManager::new(),
    }
}

fn make_daemon() -> DaemonCoreState {
    let songs = vec![
        Song { path: PathBuf::from("/music/song_a.mp3"), name: "Song A".into() },
        Song { path: PathBuf::from("/music/song_b.mp3"), name: "Song B".into() },
        Song { path: PathBuf::from("/music/song_c.mp3"), name: "Song C".into() },
    ];
    DaemonCoreState::new(songs, 1.0, 0.01, 1.5)
}

fn initial_snapshot(daemon: &DaemonCoreState) -> DaemonState {
    DaemonState {
        sinks: daemon.sinks_to_info(),
        songs: daemon.songs_to_info(),
        selected_sink: daemon.selected_sink,
        selected_song: daemon.selected_song,
        volume: daemon.volume,
        comfort_noise: daemon.comfort_noise,
        eq_mid_boost: daemon.eq_mid_boost,
        now_playing: daemon.now_playing.clone(),
        active_playbacks: vec![],
        ..Default::default()
    }
}

fn apply_events(client: &mut ClientAppState, events: Vec<DaemonEvent>) {
    for event in events {
        client.apply_event(event);
    }
}

// ── SelectSink ──

#[test]
fn test_select_sink_valid() {
    let mut daemon = make_daemon();
    daemon.sinks = vec![
        PwSink { id: 1, name: "spk".into(), description: "Speakers".into(), kind: DeviceKind::Output },
        PwSink { id: 2, name: "hdmi".into(), description: "HDMI".into(), kind: DeviceKind::Output },
    ];
    let mut client = make_client(initial_snapshot(&daemon));

    let (events, side_effects) = daemon.apply_command(ClientCommand::SelectSink(1));
    assert!(side_effects.is_empty());
    apply_events(&mut client, events);

    assert_eq!(daemon.selected_sink, 1);
    assert_eq!(client.daemon_state.selected_sink, 1);
}

#[test]
fn test_select_sink_out_of_bounds() {
    let mut daemon = make_daemon();
    daemon.sinks = vec![
        PwSink { id: 1, name: "spk".into(), description: "Speakers".into(), kind: DeviceKind::Output },
    ];
    let mut client = make_client(initial_snapshot(&daemon));

    let (events, side_effects) = daemon.apply_command(ClientCommand::SelectSink(99));
    assert!(side_effects.is_empty());
    apply_events(&mut client, events);

    // Selection unchanged
    assert_eq!(daemon.selected_sink, 0);
    assert_eq!(client.daemon_state.selected_sink, 0);
}

// ── SelectSong ──

#[test]
fn test_select_song_valid() {
    let mut daemon = make_daemon();
    let mut client = make_client(initial_snapshot(&daemon));

    let (events, side_effects) = daemon.apply_command(ClientCommand::SelectSong(2));
    assert!(side_effects.is_empty());
    apply_events(&mut client, events);

    assert_eq!(daemon.selected_song, 2);
    assert_eq!(client.daemon_state.selected_song, 2);
}

#[test]
fn test_select_song_out_of_bounds() {
    let mut daemon = make_daemon();
    let mut client = make_client(initial_snapshot(&daemon));

    let (events, _) = daemon.apply_command(ClientCommand::SelectSong(100));
    apply_events(&mut client, events);

    assert_eq!(daemon.selected_song, 0);
    assert_eq!(client.daemon_state.selected_song, 0);
}

// ── SetVolume ──

#[test]
fn test_set_volume() {
    let mut daemon = make_daemon();
    let mut client = make_client(initial_snapshot(&daemon));

    let (events, side_effects) = daemon.apply_command(ClientCommand::SetVolume(0.5));
    assert!(side_effects.contains(&SideEffect::SaveConfig));
    apply_events(&mut client, events);

    assert_eq!(daemon.volume, 0.5);
    assert_eq!(client.daemon_state.volume, 0.5);
}

#[test]
fn test_set_volume_clamped() {
    let mut daemon = make_daemon();
    let mut client = make_client(initial_snapshot(&daemon));

    let (events, _) = daemon.apply_command(ClientCommand::SetVolume(100.0));
    apply_events(&mut client, events);
    assert_eq!(daemon.volume, 5.0);
    assert_eq!(client.daemon_state.volume, 5.0);

    let (events, _) = daemon.apply_command(ClientCommand::SetVolume(-1.0));
    apply_events(&mut client, events);
    assert_eq!(daemon.volume, 0.0);
    assert_eq!(client.daemon_state.volume, 0.0);
}

// ── SetComfortNoise ──

#[test]
fn test_set_comfort_noise() {
    let mut daemon = make_daemon();
    let mut client = make_client(initial_snapshot(&daemon));

    let (events, side_effects) = daemon.apply_command(ClientCommand::SetComfortNoise(0.03));
    assert!(side_effects.contains(&SideEffect::SaveConfig));
    apply_events(&mut client, events);

    assert_eq!(daemon.comfort_noise, 0.03);
    assert_eq!(client.daemon_state.comfort_noise, 0.03);
}

#[test]
fn test_set_comfort_noise_clamped() {
    let mut daemon = make_daemon();
    let mut client = make_client(initial_snapshot(&daemon));

    let (events, _) = daemon.apply_command(ClientCommand::SetComfortNoise(1.0));
    apply_events(&mut client, events);
    assert_eq!(daemon.comfort_noise, 0.05);
}

// ── SetEqMidBoost ──

#[test]
fn test_set_eq_mid_boost() {
    let mut daemon = make_daemon();
    let mut client = make_client(initial_snapshot(&daemon));

    let (events, side_effects) = daemon.apply_command(ClientCommand::SetEqMidBoost(2.0));
    assert!(side_effects.contains(&SideEffect::SaveConfig));
    apply_events(&mut client, events);

    assert_eq!(daemon.eq_mid_boost, 2.0);
    assert_eq!(client.daemon_state.eq_mid_boost, 2.0);
}

#[test]
fn test_set_eq_mid_boost_clamped() {
    let mut daemon = make_daemon();
    let mut client = make_client(initial_snapshot(&daemon));

    let (events, _) = daemon.apply_command(ClientCommand::SetEqMidBoost(10.0));
    apply_events(&mut client, events);
    assert_eq!(daemon.eq_mid_boost, 3.0);
}

// ── AddSong ──

#[test]
fn test_add_song() {
    let mut daemon = make_daemon();
    let mut client = make_client(initial_snapshot(&daemon));
    let initial_count = daemon.songs.len();

    let (events, side_effects) = daemon.apply_command(ClientCommand::AddSong("/new/track.mp3".into()));
    assert!(side_effects.contains(&SideEffect::SaveConfig));
    apply_events(&mut client, events);

    assert_eq!(daemon.songs.len(), initial_count + 1);
    assert_eq!(daemon.songs.last().unwrap().name, "track.mp3");
    assert_eq!(client.daemon_state.songs.len(), initial_count + 1);
    assert_eq!(client.daemon_state.songs.last().unwrap().name, "track.mp3");
}

// ── RemoveSong ──

#[test]
fn test_remove_song() {
    let mut daemon = make_daemon();
    let mut client = make_client(initial_snapshot(&daemon));

    // Select last song, then remove it
    daemon.selected_song = 2;
    let (events, side_effects) = daemon.apply_command(ClientCommand::RemoveSong(2));
    assert!(side_effects.contains(&SideEffect::SaveConfig));
    apply_events(&mut client, events);

    assert_eq!(daemon.songs.len(), 2);
    assert_eq!(daemon.selected_song, 1); // clamped
    assert_eq!(client.daemon_state.songs.len(), 2);
    assert_eq!(client.daemon_state.selected_song, 1);
}

#[test]
fn test_remove_song_out_of_bounds() {
    let mut daemon = make_daemon();
    let mut client = make_client(initial_snapshot(&daemon));

    let (events, side_effects) = daemon.apply_command(ClientCommand::RemoveSong(99));
    assert!(side_effects.is_empty());
    assert!(events.is_empty());

    assert_eq!(daemon.songs.len(), 3);
}

// ── Play ──

#[test]
fn test_play() {
    let mut daemon = make_daemon();

    let (events, side_effects) = daemon.apply_command(ClientCommand::Play);
    assert!(side_effects.contains(&SideEffect::PlaySong));
    // Play doesn't emit events from core — DaemonApp handles now_playing after toggle check
    assert!(events.is_empty());
    // Core doesn't set now_playing; DaemonApp::play_selected_song does
    assert_eq!(daemon.now_playing, None);
}

#[test]
fn test_play_selected_song() {
    let mut daemon = make_daemon();
    daemon.selected_song = 1;

    let (events, side_effects) = daemon.apply_command(ClientCommand::Play);
    assert!(side_effects.contains(&SideEffect::PlaySong));
    assert!(events.is_empty());
}

// ── Quit ──

#[test]
fn test_quit() {
    let mut daemon = make_daemon();
    let mut client = make_client(initial_snapshot(&daemon));

    let (events, side_effects) = daemon.apply_command(ClientCommand::Quit);
    assert!(side_effects.is_empty());
    apply_events(&mut client, events);

    assert!(client.should_quit);
}

// ── RefreshSinks ──

#[test]
fn test_refresh_sinks() {
    let mut daemon = make_daemon();

    let (events, side_effects) = daemon.apply_command(ClientCommand::RefreshSinks);
    assert!(side_effects.contains(&SideEffect::RefreshSinks));
    assert!(events.is_empty());
}

// ── GetState ──

#[test]
fn test_get_state_returns_no_events() {
    let mut daemon = make_daemon();

    let (events, side_effects) = daemon.apply_command(ClientCommand::GetState);
    // GetState is handled by DaemonApp, not core — core returns nothing
    assert!(events.is_empty());
    assert!(side_effects.is_empty());
}

// ── apply_sinks_update ──

#[test]
fn test_apply_sinks_update() {
    let mut daemon = make_daemon();
    let mut client = make_client(initial_snapshot(&daemon));

    let new_sinks = vec![
        PwSink { id: 10, name: "mic".into(), description: "USB Mic".into(), kind: DeviceKind::Input },
        PwSink { id: 20, name: "spk".into(), description: "Headphones".into(), kind: DeviceKind::Output },
    ];

    let events = daemon.apply_sinks_update(new_sinks);
    apply_events(&mut client, events);

    assert_eq!(daemon.sinks.len(), 2);
    assert_eq!(client.daemon_state.sinks.len(), 2);
    assert_eq!(client.daemon_state.sinks[0].id, 10);
}

#[test]
fn test_apply_sinks_update_clamps_selection() {
    let mut daemon = make_daemon();
    daemon.sinks = vec![
        PwSink { id: 1, name: "a".into(), description: "A".into(), kind: DeviceKind::Output },
        PwSink { id: 2, name: "b".into(), description: "B".into(), kind: DeviceKind::Output },
        PwSink { id: 3, name: "c".into(), description: "C".into(), kind: DeviceKind::Output },
    ];
    daemon.selected_sink = 2;

    let events = daemon.apply_sinks_update(vec![
        PwSink { id: 1, name: "a".into(), description: "A".into(), kind: DeviceKind::Output },
    ]);

    assert_eq!(daemon.selected_sink, 0);
    assert_eq!(events.len(), 1);
}

// ── apply_playback_finished ──

#[test]
fn test_apply_playback_finished() {
    let mut daemon = make_daemon();
    daemon.now_playing = Some("Song A".into());
    let mut client = make_client(initial_snapshot(&daemon));

    let events = daemon.apply_playback_finished();
    apply_events(&mut client, events);

    assert_eq!(daemon.now_playing, None);
    assert_eq!(client.daemon_state.now_playing, None);
}

// ── Mixed command sequence ──

#[test]
fn test_mixed_command_sequence() {
    let mut daemon = make_daemon();
    daemon.sinks = vec![
        PwSink { id: 1, name: "spk".into(), description: "Speakers".into(), kind: DeviceKind::Output },
        PwSink { id: 2, name: "hdmi".into(), description: "HDMI".into(), kind: DeviceKind::Output },
    ];
    let mut client = make_client(initial_snapshot(&daemon));

    // 1. Select sink
    let (events, _) = daemon.apply_command(ClientCommand::SelectSink(1));
    apply_events(&mut client, events);
    assert_eq!(client.daemon_state.selected_sink, 1);

    // 2. Set volume
    let (events, _) = daemon.apply_command(ClientCommand::SetVolume(2.5));
    apply_events(&mut client, events);
    assert_eq!(client.daemon_state.volume, 2.5);

    // 3. Select song
    let (events, _) = daemon.apply_command(ClientCommand::SelectSong(2));
    apply_events(&mut client, events);
    assert_eq!(client.daemon_state.selected_song, 2);

    // 4. Add a song
    let (events, _) = daemon.apply_command(ClientCommand::AddSong("/new.mp3".into()));
    apply_events(&mut client, events);
    assert_eq!(client.daemon_state.songs.len(), 4);

    // 5. Play (core delegates to DaemonApp, no events/now_playing from core)
    let (events, effects) = daemon.apply_command(ClientCommand::Play);
    assert!(effects.contains(&SideEffect::PlaySong));
    apply_events(&mut client, events);

    // 6. Set comfort noise
    let (events, _) = daemon.apply_command(ClientCommand::SetComfortNoise(0.02));
    apply_events(&mut client, events);
    assert_eq!(client.daemon_state.comfort_noise, 0.02);

    // 7. Remove song 0
    let (events, _) = daemon.apply_command(ClientCommand::RemoveSong(0));
    apply_events(&mut client, events);
    assert_eq!(client.daemon_state.songs.len(), 3);

    // Verify cumulative state
    assert_eq!(daemon.volume, 2.5);
    assert_eq!(daemon.comfort_noise, 0.02);
    assert_eq!(daemon.selected_sink, 1);
    assert_eq!(daemon.songs.len(), 3);
    // now_playing is set by DaemonApp, not core
    assert_eq!(daemon.now_playing, None);
}
