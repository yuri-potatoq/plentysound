use plentysound::client::ClientAppState;
use plentysound::protocol::{
    ClientCommand, DaemonEvent, DaemonState, PlentyAPI, PlentyAPIImpl, PlaybackInfo, SinkInfo,
    SongInfo,
};
use plentysound::ui::interaction::InteractionManager;

use crate::helpers::MockAsyncStream;

mod helpers;

/// Create a ClientAppState with given DaemonState for testing.
fn make_app_state(daemon_state: DaemonState) -> ClientAppState {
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

async fn send_recv_apply(
    api: &PlentyAPIImpl<MockAsyncStream>,
    state: &mut ClientAppState,
    event: DaemonEvent,
) {
    api.send_daemon_event(event).await.expect("send event");
    let received = api.get_daemon_event().await.expect("get event").unwrap();
    state.apply_event(received);
}


#[tokio::test]
async fn test_send_and_receive_state() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);

    let state = DaemonState {
        sinks: vec![SinkInfo {
            id: 1,
            name: "sink1".into(),
            description: "Test Speaker".into(),
            kind: "Output".into(),
        }],
        songs: vec![SongInfo {
            path: "/test.mp3".into(),
            name: "Test Song".into(),
        }],
        selected_sink: 0,
        selected_song: 0,
        volume: 1.0,
        comfort_noise: 0.0,
        eq_mid_boost: 0.0,
        now_playing: None,
        active_playbacks: vec![],
        ..Default::default()
    };

    api.send_state(state.clone()).await.expect("send_state");
    let received = api.get_state().await.expect("get_state");
    assert_eq!(received, Some(state));
}

#[tokio::test]
async fn test_send_and_receive_daemon_event() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);

    let event = DaemonEvent::NowPlaying(Some("My Song".into()));
    api.send_daemon_event(event.clone())
        .await
        .expect("send_daemon_event");

    let received = api.get_daemon_event().await.expect("get_daemon_event");
    assert_eq!(received, Some(event));
}

#[tokio::test]
async fn test_send_and_receive_client_command() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);

    api.select_song(42).await.expect("select_song");
    let received = api.get_client_command().await.expect("get_client_command");
    assert_eq!(received, Some(ClientCommand::SelectSong(42)));
}

#[tokio::test]
async fn test_send_default_state_roundtrip() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);

    let initial_state = DaemonState::default();
    api.send_state(initial_state.clone())
        .await
        .expect("send initial state");
    let received = api.get_state().await.expect("receive initial state");
    assert_eq!(received, Some(initial_state));
}

#[tokio::test]
async fn test_playback_event_roundtrip() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);

    let event = DaemonEvent::PlaybackStarted(PlaybackInfo {
        song_path: "/music/test.mp3".into(),
        song_name: "Test".into(),
        duration_seconds: 120.0,
        elapsed_seconds: 0.0,
        playback_id: 7,
    });

    api.send_daemon_event(event.clone())
        .await
        .expect("send playback event");
    let received = api.get_daemon_event().await.expect("get playback event");
    assert_eq!(received, Some(event));
}

#[tokio::test]
async fn test_volume_command_roundtrip() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);

    api.set_volume(3.5).await.expect("set_volume");
    let received = api.get_client_command().await.expect("get_client_command");
    assert_eq!(received, Some(ClientCommand::SetVolume(3.5)));
}

#[tokio::test]
async fn test_multiple_messages_in_sequence() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);

    api.send_daemon_event(DaemonEvent::Shutdown)
        .await
        .expect("send shutdown");
    api.send_daemon_event(DaemonEvent::PlaybackFinished)
        .await
        .expect("send playback finished");

    let first = api.get_daemon_event().await.expect("get first");
    let second = api.get_daemon_event().await.expect("get second");

    assert_eq!(first, Some(DaemonEvent::Shutdown));
    assert_eq!(second, Some(DaemonEvent::PlaybackFinished));
}

#[tokio::test]
async fn test_prefilled_stream_read() {
    let state = DaemonState::default();
    let json = serde_json::to_vec(&state).unwrap();
    let mut data = (json.len() as u32).to_le_bytes().to_vec();
    data.extend_from_slice(&json);

    let stream = MockAsyncStream::with_data(data);
    let api = PlentyAPIImpl::new(stream);

    let received = api.get_state().await.expect("get_state from prefilled");
    assert_eq!(received, Some(state));
}

// ── Partial event tests using ClientAppState::apply_event ──

#[tokio::test]
async fn test_partial_sinks_updated() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState::default());

    let new_sinks = vec![
        SinkInfo { id: 10, name: "mic".into(), description: "USB Microphone".into(), kind: "Input".into() },
        SinkInfo { id: 20, name: "spk".into(), description: "Headphones".into(), kind: "Output".into() },
    ];

    send_recv_apply(&api, &mut app, DaemonEvent::SinksUpdated(new_sinks.clone())).await;

    assert_eq!(app.daemon_state.sinks, new_sinks);
    assert_eq!(app.daemon_state.volume, 0.0);
    assert!(app.daemon_state.songs.is_empty());
}

#[tokio::test]
async fn test_partial_sinks_updated_clamps_selection() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState {
        selected_sink: 5,
        ..Default::default()
    });

    let one_sink = vec![SinkInfo {
        id: 1, name: "sink".into(), description: "Only Sink".into(), kind: "Output".into(),
    }];

    send_recv_apply(&api, &mut app, DaemonEvent::SinksUpdated(one_sink)).await;
    assert_eq!(app.daemon_state.selected_sink, 0);
}

#[tokio::test]
async fn test_partial_sink_selected() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState::default());

    send_recv_apply(&api, &mut app, DaemonEvent::SinkSelected(3)).await;
    assert_eq!(app.daemon_state.selected_sink, 3);
}

#[tokio::test]
async fn test_partial_song_selected() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState::default());

    send_recv_apply(&api, &mut app, DaemonEvent::SongSelected(7)).await;
    assert_eq!(app.daemon_state.selected_song, 7);
}

#[tokio::test]
async fn test_partial_volume_changed() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState::default());

    send_recv_apply(&api, &mut app, DaemonEvent::VolumeChanged(3.5)).await;
    assert_eq!(app.daemon_state.volume, 3.5);
    // Other fields untouched
    assert_eq!(app.daemon_state.comfort_noise, 0.0);
}

#[tokio::test]
async fn test_partial_comfort_noise_changed() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState::default());

    send_recv_apply(&api, &mut app, DaemonEvent::ComfortNoiseChanged(0.025)).await;
    assert_eq!(app.daemon_state.comfort_noise, 0.025);
}

#[tokio::test]
async fn test_partial_eq_mid_boost_changed() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState::default());

    send_recv_apply(&api, &mut app, DaemonEvent::EqMidBoostChanged(1.5)).await;
    assert_eq!(app.daemon_state.eq_mid_boost, 1.5);
}

#[tokio::test]
async fn test_partial_song_added() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState::default());

    let song = SongInfo { path: "/music/new.mp3".into(), name: "New Song".into() };
    send_recv_apply(&api, &mut app, DaemonEvent::SongAdded(song.clone())).await;

    assert_eq!(app.daemon_state.songs.len(), 1);
    assert_eq!(app.daemon_state.songs[0], song);
}

#[tokio::test]
async fn test_partial_song_removed() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState {
        songs: vec![
            SongInfo { path: "/a.mp3".into(), name: "A".into() },
            SongInfo { path: "/b.mp3".into(), name: "B".into() },
            SongInfo { path: "/c.mp3".into(), name: "C".into() },
        ],
        selected_song: 2,
        ..Default::default()
    });

    // Remove middle song, selected_song adjusted by daemon
    send_recv_apply(&api, &mut app, DaemonEvent::SongRemoved { index: 1, new_selected: 1 }).await;

    assert_eq!(app.daemon_state.songs.len(), 2);
    assert_eq!(app.daemon_state.songs[0].name, "A");
    assert_eq!(app.daemon_state.songs[1].name, "C");
    assert_eq!(app.daemon_state.selected_song, 1);
}

#[tokio::test]
async fn test_partial_now_playing_lifecycle() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState::default());

    assert_eq!(app.daemon_state.now_playing, None);

    send_recv_apply(&api, &mut app, DaemonEvent::NowPlaying(Some("Song A".into()))).await;
    assert_eq!(app.daemon_state.now_playing, Some("Song A".into()));

    send_recv_apply(&api, &mut app, DaemonEvent::NowPlaying(Some("Song B".into()))).await;
    assert_eq!(app.daemon_state.now_playing, Some("Song B".into()));

    send_recv_apply(&api, &mut app, DaemonEvent::PlaybackFinished).await;
    assert_eq!(app.daemon_state.now_playing, None);
}

#[tokio::test]
async fn test_partial_playback_lifecycle() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState::default());

    let playback = PlaybackInfo {
        song_path: "/music/test.mp3".into(),
        song_name: "Test".into(),
        duration_seconds: 200.0,
        elapsed_seconds: 0.0,
        playback_id: 42,
    };

    send_recv_apply(&api, &mut app, DaemonEvent::PlaybackStarted(playback.clone())).await;
    assert_eq!(app.daemon_state.active_playbacks.len(), 1);
    assert_eq!(app.daemon_state.active_playbacks[0].elapsed_seconds, 0.0);

    send_recv_apply(&api, &mut app, DaemonEvent::PlaybackProgress(42, 55.5)).await;
    assert_eq!(app.daemon_state.active_playbacks[0].elapsed_seconds, 55.5);

    send_recv_apply(&api, &mut app, DaemonEvent::PlaybackStopped(42)).await;
    assert!(app.daemon_state.active_playbacks.is_empty());
}

#[tokio::test]
async fn test_partial_progress_unknown_playback_is_noop() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState::default());

    send_recv_apply(&api, &mut app, DaemonEvent::PlaybackProgress(999, 10.0)).await;
    assert!(app.daemon_state.active_playbacks.is_empty());
}

#[tokio::test]
async fn test_partial_multiple_concurrent_playbacks() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState::default());

    let pb1 = PlaybackInfo {
        song_path: "/a.mp3".into(), song_name: "Song A".into(),
        duration_seconds: 100.0, elapsed_seconds: 0.0, playback_id: 1,
    };
    let pb2 = PlaybackInfo {
        song_path: "/b.mp3".into(), song_name: "Song B".into(),
        duration_seconds: 200.0, elapsed_seconds: 0.0, playback_id: 2,
    };

    send_recv_apply(&api, &mut app, DaemonEvent::PlaybackStarted(pb1)).await;
    send_recv_apply(&api, &mut app, DaemonEvent::PlaybackStarted(pb2)).await;
    assert_eq!(app.daemon_state.active_playbacks.len(), 2);

    send_recv_apply(&api, &mut app, DaemonEvent::PlaybackProgress(2, 30.0)).await;
    assert_eq!(app.daemon_state.active_playbacks[0].elapsed_seconds, 0.0);
    assert_eq!(app.daemon_state.active_playbacks[1].elapsed_seconds, 30.0);

    send_recv_apply(&api, &mut app, DaemonEvent::PlaybackStopped(1)).await;
    assert_eq!(app.daemon_state.active_playbacks.len(), 1);
    assert_eq!(app.daemon_state.active_playbacks[0].playback_id, 2);
}

#[tokio::test]
async fn test_full_state_event_overwrites_partials() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState::default());

    send_recv_apply(&api, &mut app, DaemonEvent::NowPlaying(Some("Old Song".into()))).await;
    send_recv_apply(&api, &mut app, DaemonEvent::PlaybackStarted(PlaybackInfo {
        song_path: "/old.mp3".into(), song_name: "Old".into(),
        duration_seconds: 60.0, elapsed_seconds: 10.0, playback_id: 1,
    })).await;

    let fresh = DaemonState {
        volume: 2.0,
        songs: vec![SongInfo { path: "/new.mp3".into(), name: "New Song".into() }],
        ..Default::default()
    };
    send_recv_apply(&api, &mut app, DaemonEvent::State(fresh.clone())).await;

    assert_eq!(app.daemon_state, fresh);
    assert_eq!(app.daemon_state.now_playing, None);
    assert!(app.daemon_state.active_playbacks.is_empty());
}

#[tokio::test]
async fn test_shutdown_sets_should_quit() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState::default());

    assert!(!app.should_quit);
    send_recv_apply(&api, &mut app, DaemonEvent::Shutdown).await;
    assert!(app.should_quit);
}

#[tokio::test]
async fn test_mixed_partial_event_stream() {
    let stream = MockAsyncStream::new();
    let api = PlentyAPIImpl::new(stream);
    let mut app = make_app_state(DaemonState::default());

    // 1. Initial full state
    let initial = DaemonState {
        sinks: vec![SinkInfo {
            id: 1, name: "spk".into(), description: "Speakers".into(), kind: "Output".into(),
        }],
        songs: vec![SongInfo { path: "/song.mp3".into(), name: "My Song".into() }],
        volume: 1.0,
        ..Default::default()
    };
    send_recv_apply(&api, &mut app, DaemonEvent::State(initial)).await;

    // 2. PipeWire detects a new device
    send_recv_apply(&api, &mut app, DaemonEvent::SinksUpdated(vec![
        SinkInfo { id: 1, name: "spk".into(), description: "Speakers".into(), kind: "Output".into() },
        SinkInfo { id: 2, name: "hdmi".into(), description: "HDMI Audio".into(), kind: "Output".into() },
    ])).await;
    assert_eq!(app.daemon_state.sinks.len(), 2);
    assert_eq!(app.daemon_state.songs.len(), 1);
    assert_eq!(app.daemon_state.volume, 1.0);

    // 3. Volume change
    send_recv_apply(&api, &mut app, DaemonEvent::VolumeChanged(2.5)).await;
    assert_eq!(app.daemon_state.volume, 2.5);
    assert_eq!(app.daemon_state.sinks.len(), 2);

    // 4. Add a song
    send_recv_apply(&api, &mut app, DaemonEvent::SongAdded(
        SongInfo { path: "/new.mp3".into(), name: "New Song".into() },
    )).await;
    assert_eq!(app.daemon_state.songs.len(), 2);

    // 5. Select the new song
    send_recv_apply(&api, &mut app, DaemonEvent::SongSelected(1)).await;
    assert_eq!(app.daemon_state.selected_song, 1);

    // 6. Play
    send_recv_apply(&api, &mut app, DaemonEvent::NowPlaying(Some("New Song".into()))).await;
    send_recv_apply(&api, &mut app, DaemonEvent::PlaybackStarted(PlaybackInfo {
        song_path: "/new.mp3".into(), song_name: "New Song".into(),
        duration_seconds: 180.0, elapsed_seconds: 0.0, playback_id: 100,
    })).await;

    // 7. Progress
    send_recv_apply(&api, &mut app, DaemonEvent::PlaybackProgress(100, 15.0)).await;

    assert_eq!(app.daemon_state.now_playing, Some("New Song".into()));
    assert_eq!(app.daemon_state.active_playbacks[0].elapsed_seconds, 15.0);
    assert_eq!(app.daemon_state.volume, 2.5);
    assert_eq!(app.daemon_state.songs.len(), 2);

    // 8. Song finishes
    send_recv_apply(&api, &mut app, DaemonEvent::PlaybackStopped(100)).await;
    send_recv_apply(&api, &mut app, DaemonEvent::PlaybackFinished).await;

    assert_eq!(app.daemon_state.now_playing, None);
    assert!(app.daemon_state.active_playbacks.is_empty());
    assert_eq!(app.daemon_state.sinks.len(), 2);

    // 9. Remove original song
    send_recv_apply(&api, &mut app, DaemonEvent::SongRemoved { index: 0, new_selected: 0 }).await;
    assert_eq!(app.daemon_state.songs.len(), 1);
    assert_eq!(app.daemon_state.songs[0].name, "New Song");
    assert_eq!(app.daemon_state.selected_song, 0);
}
