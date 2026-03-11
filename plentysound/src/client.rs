use crate::filebrowser::FileBrowser;
use crate::log;
use crate::protocol::{
    socket_path, DaemonEvent, DaemonState, PlentyAPI, PlentyAPIImpl, SinkInfo, SongInfo,
};
use crate::ui::interaction::InteractionManager;
use anyhow::{Context, Result};
use crossterm::event::{
    DisableMouseCapture, EnableMouseCapture, Event as CrossTermEvent, KeyCode, KeyEvent,
    MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::{execute, terminal};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io;
use std::sync::Arc;
use tokio::net::UnixStream;

#[cfg(feature = "transcriber")]
use crate::protocol::WordDetectorStatus;
#[cfg(feature = "transcriber")]
use crate::textinput::TextInput;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Sinks,
    Volume,
    AudioFx,
    AddButton,
    #[cfg(feature = "transcriber")]
    WordDetectorButton,
    Songs,
    #[cfg(feature = "transcriber")]
    WordBindings,
}

#[cfg(feature = "transcriber")]
pub enum TranscriberOverlay {
    SelectSource { selected: usize },
    SelectOutput { selected: usize },
    EnterWord { input: TextInput },
    PickSong { word: String, selected: usize },
}

pub struct ClientAppState {
    pub daemon_state: DaemonState,
    pub focus: Panel,
    pub selected_fx: usize,
    pub file_browser: Option<FileBrowser>,
    pub should_quit: bool,
    pub status_message: Option<String>,

    #[cfg(feature = "transcriber")]
    pub transcriber_overlay: Option<TranscriberOverlay>,
    #[cfg(feature = "transcriber")]
    pub detector_source_node: Option<u32>,
    #[cfg(feature = "transcriber")]
    pub detector_source_description: Option<String>,
    #[cfg(feature = "transcriber")]
    pub detector_output_description: Option<String>,
    #[cfg(feature = "transcriber")]
    pub selected_word_binding: usize,

    // UI interaction state - rebuilt every frame
    pub interaction: InteractionManager,
}

impl ClientAppState {
    /// Apply a DaemonEvent to update state.
    /// This is the single source of truth for how events mutate client state.
    pub fn apply_event(&mut self, event: DaemonEvent) {
        match event {
            DaemonEvent::State(s) => {
                #[cfg(feature = "transcriber")]
                if let WordDetectorStatus::DownloadFailed(ref msg) = s.word_detector_status {
                    self.status_message =
                        Some(format!("Model download failed: {}", msg));
                }
                self.daemon_state = s;
            }
            DaemonEvent::SinksUpdated(sinks) => {
                self.daemon_state.sinks = sinks;
                if self.daemon_state.selected_sink >= self.daemon_state.sinks.len()
                    && !self.daemon_state.sinks.is_empty()
                {
                    self.daemon_state.selected_sink = self.daemon_state.sinks.len() - 1;
                }
            }
            DaemonEvent::SinkSelected(idx) => {
                self.daemon_state.selected_sink = idx;
            }
            DaemonEvent::SongSelected(idx) => {
                self.daemon_state.selected_song = idx;
            }
            DaemonEvent::VolumeChanged(v) => {
                self.daemon_state.volume = v;
            }
            DaemonEvent::ComfortNoiseChanged(v) => {
                self.daemon_state.comfort_noise = v;
            }
            DaemonEvent::EqMidBoostChanged(v) => {
                self.daemon_state.eq_mid_boost = v;
            }
            DaemonEvent::SongAdded(song) => {
                self.daemon_state.songs.push(song);
            }
            DaemonEvent::SongRemoved {
                index,
                new_selected,
            } => {
                if index < self.daemon_state.songs.len() {
                    self.daemon_state.songs.remove(index);
                }
                self.daemon_state.selected_song = new_selected;
            }
            DaemonEvent::PlaybackFinished => {
                self.daemon_state.now_playing = None;
            }
            DaemonEvent::NowPlaying(np) => {
                self.daemon_state.now_playing = np;
            }
            DaemonEvent::PlaybackStarted(info) => {
                self.daemon_state.active_playbacks.push(info);
            }
            DaemonEvent::PlaybackProgress(id, elapsed) => {
                if let Some(pb) = self
                    .daemon_state
                    .active_playbacks
                    .iter_mut()
                    .find(|pb| pb.playback_id == id)
                {
                    pb.elapsed_seconds = elapsed;
                }
            }
            DaemonEvent::PlaybackStopped(id) => {
                self.daemon_state
                    .active_playbacks
                    .retain(|pb| pb.playback_id != id);
            }
            DaemonEvent::Shutdown => {
                self.should_quit = true;
            }
            #[cfg(feature = "transcriber")]
            DaemonEvent::WordDetected(word) => {
                self.status_message = Some(format!("Word detected: \"{}\"", word));
            }
            #[cfg(feature = "transcriber")]
            DaemonEvent::WordDetectorStatusChanged(status) => {
                if let WordDetectorStatus::DownloadFailed(ref msg) = status {
                    self.status_message =
                        Some(format!("Model download failed: {}", msg));
                }
                self.daemon_state.word_detector_status = status;
            }
            #[cfg(feature = "transcriber")]
            DaemonEvent::WordMappingAdded(mapping) => {
                self.daemon_state.word_mappings.push(mapping);
            }
            #[cfg(feature = "transcriber")]
            DaemonEvent::WordMappingRemoved(idx) => {
                if idx < self.daemon_state.word_mappings.len() {
                    self.daemon_state.word_mappings.remove(idx);
                }
            }
        }
    }
}

pub struct ClientApp {
    pub state: ClientAppState,
    protocol_api: Arc<dyn PlentyAPI>,
}

pub enum AppEvent {
    DaemonEvent(DaemonEvent),
    UIEvent(CrossTermEvent),
}

impl ClientApp {
    fn new_with_state(protocol_api: Arc<dyn PlentyAPI>, daemon_state: DaemonState) -> Result<Self> {
        Ok(ClientApp {
            state: ClientAppState {
                daemon_state,
                focus: Panel::Sinks,
                selected_fx: 0,
                file_browser: None,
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
                should_quit: false,
                status_message: None,
                interaction: InteractionManager::new(),
            },
            protocol_api,
        })
    }

    fn handle_daemon_events(&mut self, evt: DaemonEvent) {
        log::log_info(format!("CLIENT {:?}", evt));
        self.state.apply_event(evt);
    }

    fn handle_ui_event(&mut self, ev: CrossTermEvent) {
        match ev {
            CrossTermEvent::Key(key) => {
                #[cfg(feature = "transcriber")]
                if self.state.transcriber_overlay.is_some() {
                    self.handle_overlay_key(key);
                    return;
                }
                if self.state.file_browser.is_some() {
                    self.handle_filebrowser_key(key);
                } else {
                    self.handle_main_key(key);
                }
            }
            CrossTermEvent::Mouse(mouse) => {
                #[cfg(feature = "transcriber")]
                if self.state.transcriber_overlay.is_some() {
                    return;
                }
                if self.state.file_browser.is_some() {
                    self.handle_filebrowser_mouse(mouse);
                } else {
                    self.handle_mouse(mouse);
                }
            }
            _ => {}
        }
    }

    pub fn handle_event(&mut self, ev: AppEvent) {
        match ev {
            AppEvent::DaemonEvent(evt) => {
                self.handle_daemon_events(evt);
            }
            AppEvent::UIEvent(evt) => {
                self.handle_ui_event(evt);
            }
        }
    }

    fn handle_main_key(&mut self, key: KeyEvent) {
        self.state.status_message = None;
        match key.code {
            KeyCode::Char('q') => self.state.should_quit = true,
            KeyCode::Tab => self.cycle_focus(),
            KeyCode::BackTab => self.cycle_focus_back(),
            KeyCode::Left => self.handle_left(),
            KeyCode::Right => self.handle_right(),
            KeyCode::Up => self.move_up(),
            KeyCode::Down => self.move_down(),
            KeyCode::Enter => self.activate(),
            KeyCode::Char('d') | KeyCode::Delete => self.delete_selected(),
            KeyCode::Char('r') => {
                let api = Arc::clone(&self.protocol_api);
                tokio::spawn(async move {
                    let _ = api.refresh_sinks().await;
                });
            }
            _ => {}
        }
    }

    fn handle_filebrowser_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.state.file_browser = None;
            }
            KeyCode::Up => {
                if let Some(fb) = &mut self.state.file_browser {
                    fb.move_up();
                }
            }
            KeyCode::Down => {
                if let Some(fb) = &mut self.state.file_browser {
                    fb.move_down();
                }
            }
            KeyCode::Enter => {
                let selected_path = self.state.file_browser.as_mut().and_then(|fb| fb.select());
                if let Some(path) = selected_path {
                    let api = self.protocol_api.clone();
                    let path_str = path.display().to_string();
                    tokio::spawn(async move {
                        let _ = api.add_song(path_str).await;
                    });
                    self.state.file_browser = None;
                }
            }
            KeyCode::Backspace => {
                if let Some(fb) = &mut self.state.file_browser {
                    fb.navigate_parent();
                }
            }
            _ => {}
        }
    }

    #[cfg(feature = "transcriber")]
    fn handle_overlay_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.state.transcriber_overlay = None;
            }
            _ => {
                let overlay = self.state.transcriber_overlay.take();
                match overlay {
                    Some(TranscriberOverlay::SelectSource { mut selected }) => {
                        let input_sinks: Vec<_> = self
                            .state
                            .daemon_state
                            .sinks
                            .iter()
                            .filter(|s| s.kind == "Input")
                            .collect();
                        match key.code {
                            KeyCode::Up => {
                                if selected > 0 {
                                    selected -= 1;
                                }
                            }
                            KeyCode::Down => {
                                if !input_sinks.is_empty() && selected < input_sinks.len() - 1 {
                                    selected += 1;
                                }
                            }
                            KeyCode::Enter => {
                                if let Some(sink) = input_sinks.get(selected) {
                                    self.state.detector_source_node = Some(sink.id);
                                    self.state.detector_source_description =
                                        Some(sink.description.clone());
                                    self.state.transcriber_overlay =
                                        Some(TranscriberOverlay::SelectOutput { selected: 0 });
                                    return;
                                }
                            }
                            _ => {}
                        }
                        self.state.transcriber_overlay =
                            Some(TranscriberOverlay::SelectSource { selected });
                    }
                    Some(TranscriberOverlay::SelectOutput { mut selected }) => {
                        let output_sinks: Vec<_> = self
                            .state
                            .daemon_state
                            .sinks
                            .iter()
                            .filter(|s| s.kind == "Output")
                            .collect();
                        match key.code {
                            KeyCode::Up => {
                                if selected > 0 {
                                    selected -= 1;
                                }
                            }
                            KeyCode::Down => {
                                if !output_sinks.is_empty() && selected < output_sinks.len() - 1 {
                                    selected += 1;
                                }
                            }
                            KeyCode::Enter => {
                                if let Some(sink) = output_sinks.get(selected) {
                                    self.state.detector_output_description =
                                        Some(sink.description.clone());
                                    // Select this output sink in the main app
                                    if let Some(idx) = self
                                        .state
                                        .daemon_state
                                        .sinks
                                        .iter()
                                        .position(|s| s.id == sink.id)
                                    {
                                        let api = self.protocol_api.clone();
                                        tokio::spawn(async move {
                                            let _ = api.select_sink(idx).await;
                                        });
                                    }
                                    self.state.transcriber_overlay =
                                        Some(TranscriberOverlay::EnterWord {
                                            input: TextInput::new(),
                                        });
                                    return;
                                }
                            }
                            _ => {}
                        }
                        self.state.transcriber_overlay =
                            Some(TranscriberOverlay::SelectOutput { selected });
                    }
                    Some(TranscriberOverlay::EnterWord { mut input }) => {
                        match key.code {
                            KeyCode::Enter => {
                                if !input.is_empty() {
                                    let word = input.as_str().to_string();
                                    self.state.transcriber_overlay =
                                        Some(TranscriberOverlay::PickSong { word, selected: 0 });
                                    return;
                                }
                            }
                            KeyCode::Backspace => {
                                input.backspace();
                            }
                            KeyCode::Char(c) => {
                                input.push_char(c);
                            }
                            _ => {}
                        }
                        self.state.transcriber_overlay =
                            Some(TranscriberOverlay::EnterWord { input });
                    }
                    Some(TranscriberOverlay::PickSong { word, mut selected }) => {
                        match key.code {
                            KeyCode::Up => {
                                if selected > 0 {
                                    selected -= 1;
                                }
                            }
                            KeyCode::Down => {
                                if !self.state.daemon_state.songs.is_empty()
                                    && selected < self.state.daemon_state.songs.len() - 1
                                {
                                    selected += 1;
                                }
                            }
                            KeyCode::Enter => {
                                if selected < self.state.daemon_state.songs.len() {
                                    let api = self.protocol_api.clone();
                                    let word_clone = word.clone();
                                    let src_desc = self
                                        .state
                                        .detector_source_description
                                        .clone()
                                        .unwrap_or_default();
                                    let out_desc = self
                                        .state
                                        .detector_output_description
                                        .clone()
                                        .unwrap_or_default();
                                    let node_id = self.state.detector_source_node;

                                    tokio::spawn(async move {
                                        let _ = api
                                            .add_word_mapping(
                                                word_clone, selected, src_desc, out_desc,
                                            )
                                            .await;
                                        // Start the detector with the selected source
                                        if let Some(node) = node_id {
                                            let _ = api.start_word_detector(node).await;
                                        }
                                    });

                                    self.state.transcriber_overlay = None;
                                    self.state.status_message = Some(format!(
                                        "Mapped \"{}\" -> {}",
                                        word, self.state.daemon_state.songs[selected].name
                                    ));
                                    return;
                                }
                            }
                            _ => {}
                        }
                        self.state.transcriber_overlay =
                            Some(TranscriberOverlay::PickSong { word, selected });
                    }
                    None => {}
                }
            }
        }
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) {
        use crate::ui::interaction::InteractionRegion;

        if mouse.kind != MouseEventKind::Down(MouseButton::Left) {
            return;
        }

        let hit_test = self.state.interaction.hit_test(mouse.column, mouse.row);
        let Some((region, hit)) = hit_test else {
            return;
        };

        match region {
            InteractionRegion::Sinks => {
                self.state.focus = Panel::Sinks;
                let idx = hit.inner_y as usize;
                if idx < self.state.daemon_state.sinks.len() {
                    let api = self.protocol_api.clone();
                    tokio::spawn(async move {
                        let _ = api.select_sink(idx).await;
                    });
                }
            }
            InteractionRegion::Volume => {
                self.state.focus = Panel::Volume;
                let vol = (hit.relative_x * 5.0).clamp(0.0, 5.0);
                self.state.daemon_state.volume = vol;
                let api = self.protocol_api.clone();
                tokio::spawn(async move {
                    let _ = api.set_volume(vol).await;
                });
            }
            InteractionRegion::AudioFx => {
                self.state.focus = Panel::AudioFx;
                self.state.selected_fx = hit.inner_y as usize;
                if hit.inner_y == 0 {
                    // Noise control
                    let val = (hit.relative_x * 0.05).clamp(0.0, 0.05);
                    self.state.daemon_state.comfort_noise = val;
                    let api = self.protocol_api.clone();
                    tokio::spawn(async move {
                        let _ = api.set_comfort_noise(val).await;
                    });
                } else if hit.inner_y == 1 {
                    // EQ control
                    let val = (hit.relative_x * 3.0).clamp(0.0, 3.0);
                    self.state.daemon_state.eq_mid_boost = val;
                    let api = self.protocol_api.clone();
                    tokio::spawn(async move {
                        let _ = api.set_eq_mid_boost(val).await;
                    });
                }
            }
            InteractionRegion::AddButton => {
                self.state.focus = Panel::AddButton;
                self.state.file_browser = Some(FileBrowser::new());
            }
            InteractionRegion::Songs => {
                self.state.focus = Panel::Songs;
                let idx = hit.inner_y as usize;
                if idx < self.state.daemon_state.songs.len() {
                    let song_name = &self.state.daemon_state.songs[idx].name;
                    // Check if clicking the stop button [■] at the end of a playing song
                    // The stop button "[■]" occupies ~4 chars at the right end
                    let is_active = self.state.daemon_state.active_playbacks
                        .iter()
                        .any(|pb| &pb.song_name == song_name);
                    if is_active && hit.relative_x > 0.85 {
                        // Stop playback for this song
                        if let Some(pb) = self.state.daemon_state.active_playbacks
                            .iter()
                            .find(|pb| &pb.song_name == song_name)
                        {
                            let api = self.protocol_api.clone();
                            let playback_id = pb.playback_id;
                            tokio::spawn(async move {
                                let _ = api.stop_playback(playback_id).await;
                            });
                        }
                    } else {
                        // Play the song
                        let api = self.protocol_api.clone();
                        tokio::spawn(async move {
                            let _ = api.select_song(idx).await;
                            let _ = api.play().await;
                        });
                    }
                }
            }
            #[cfg(feature = "transcriber")]
            InteractionRegion::WordDetectorButton => {
                self.state.focus = Panel::WordDetectorButton;
                self.activate();
            }
            #[cfg(feature = "transcriber")]
            InteractionRegion::WordBindings => {
                self.state.focus = Panel::WordBindings;
                let bindings = self.bindings_for_selected_song();
                if !bindings.is_empty() {
                    self.state.selected_word_binding =
                        (hit.inner_y as usize).min(bindings.len() - 1);
                }
            }
        }
    }

    fn handle_filebrowser_mouse(&mut self, mouse: MouseEvent) {
        if mouse.kind != MouseEventKind::Down(MouseButton::Left) {
            return;
        }

        // Compute modal area (must match render: centered_rect(60, 70, full_area))
        let (term_w, term_h) = crossterm::terminal::size().unwrap_or((80, 24));
        let full_area = ratatui::layout::Rect::new(0, 0, term_w, term_h);
        let popup_area = crate::widgets::utils::centered_rect(60, 70, full_area);

        let click_pos: ratatui::layout::Position = (mouse.column, mouse.row).into();
        if !popup_area.contains(click_pos) {
            // Click outside modal: close it
            self.state.file_browser = None;
            return;
        }

        // Translate click to entry index (account for border)
        let inner_y = mouse.row.saturating_sub(popup_area.y + 1) as usize;
        let inner_height = popup_area.height.saturating_sub(2) as usize;

        if let Some(fb) = &mut self.state.file_browser {
            // Compute scroll offset (same logic as ratatui List auto-scroll)
            let offset = if inner_height > 0 && fb.selected >= inner_height {
                fb.selected - inner_height + 1
            } else {
                0
            };
            let clicked_idx = offset + inner_y;

            if clicked_idx < fb.entries.len() {
                fb.selected = clicked_idx;
                let selected_path = fb.select();
                if let Some(path) = selected_path {
                    let api = self.protocol_api.clone();
                    let path_str = path.display().to_string();
                    tokio::spawn(async move {
                        let _ = api.add_song(path_str).await;
                    });
                    self.state.file_browser = None;
                }
            }
        }
    }

    fn cycle_focus(&mut self) {
        self.state.focus = match self.state.focus {
            Panel::Sinks => Panel::Volume,
            Panel::Volume => Panel::AudioFx,
            Panel::AudioFx => Panel::AddButton,
            #[cfg(feature = "transcriber")]
            Panel::AddButton => Panel::WordDetectorButton,
            #[cfg(feature = "transcriber")]
            Panel::WordDetectorButton => Panel::Songs,
            #[cfg(not(feature = "transcriber"))]
            Panel::AddButton => Panel::Songs,
            #[cfg(feature = "transcriber")]
            Panel::Songs => {
                if self.show_word_bindings_panel() {
                    Panel::WordBindings
                } else {
                    Panel::Sinks
                }
            }
            #[cfg(not(feature = "transcriber"))]
            Panel::Songs => Panel::Sinks,
            #[cfg(feature = "transcriber")]
            Panel::WordBindings => Panel::Sinks,
        };
    }

    fn cycle_focus_back(&mut self) {
        self.state.focus = match self.state.focus {
            #[cfg(feature = "transcriber")]
            Panel::Sinks => {
                if self.show_word_bindings_panel() {
                    Panel::WordBindings
                } else {
                    Panel::Songs
                }
            }
            #[cfg(not(feature = "transcriber"))]
            Panel::Sinks => Panel::Songs,
            Panel::Volume => Panel::Sinks,
            Panel::AudioFx => Panel::Volume,
            #[cfg(feature = "transcriber")]
            Panel::AddButton => Panel::AudioFx,
            #[cfg(feature = "transcriber")]
            Panel::WordDetectorButton => Panel::AddButton,
            #[cfg(feature = "transcriber")]
            Panel::Songs => Panel::WordDetectorButton,
            #[cfg(not(feature = "transcriber"))]
            Panel::AddButton => Panel::AudioFx,
            #[cfg(not(feature = "transcriber"))]
            Panel::Songs => Panel::AddButton,
            #[cfg(feature = "transcriber")]
            Panel::WordBindings => Panel::Songs,
        };
    }

    #[cfg(feature = "transcriber")]
    fn show_word_bindings_panel(&self) -> bool {
        matches!(
            self.state.daemon_state.word_detector_status,
            WordDetectorStatus::Ready | WordDetectorStatus::Running
        )
    }

    fn handle_left(&mut self) {
        match self.state.focus {
            Panel::Volume => {
                self.state.daemon_state.volume =
                    (self.state.daemon_state.volume - 0.05).clamp(0.0, 5.0);
                let api = self.protocol_api.clone();
                let vol = self.state.daemon_state.volume;
                tokio::spawn(async move {
                    let _ = api.set_volume(vol).await;
                });
            }
            Panel::AudioFx => match self.state.selected_fx {
                0 => {
                    self.state.daemon_state.comfort_noise =
                        (self.state.daemon_state.comfort_noise - 0.005).clamp(0.0, 0.05);
                    let api = self.protocol_api.clone();
                    let val = self.state.daemon_state.comfort_noise;
                    tokio::spawn(async move {
                        let _ = api.set_comfort_noise(val).await;
                    });
                }
                1 => {
                    self.state.daemon_state.eq_mid_boost =
                        (self.state.daemon_state.eq_mid_boost - 0.1).clamp(0.0, 3.0);
                    let api = self.protocol_api.clone();
                    let val = self.state.daemon_state.eq_mid_boost;
                    tokio::spawn(async move {
                        let _ = api.set_eq_mid_boost(val).await;
                    });
                }
                _ => {}
            },
            _ => self.cycle_focus_back(),
        }
    }

    fn handle_right(&mut self) {
        match self.state.focus {
            Panel::Volume => {
                self.state.daemon_state.volume =
                    (self.state.daemon_state.volume + 0.05).clamp(0.0, 5.0);
                let api = self.protocol_api.clone();
                let vol = self.state.daemon_state.volume;
                tokio::spawn(async move {
                    let _ = api.set_volume(vol).await;
                });
            }
            Panel::AudioFx => match self.state.selected_fx {
                0 => {
                    self.state.daemon_state.comfort_noise =
                        (self.state.daemon_state.comfort_noise + 0.005).clamp(0.0, 0.05);
                    let api = self.protocol_api.clone();
                    let val = self.state.daemon_state.comfort_noise;
                    tokio::spawn(async move {
                        let _ = api.set_comfort_noise(val).await;
                    });
                }
                1 => {
                    self.state.daemon_state.eq_mid_boost =
                        (self.state.daemon_state.eq_mid_boost + 0.1).clamp(0.0, 3.0);
                    let api = self.protocol_api.clone();
                    let val = self.state.daemon_state.eq_mid_boost;
                    tokio::spawn(async move {
                        let _ = api.set_eq_mid_boost(val).await;
                    });
                }
                _ => {}
            },
            _ => self.cycle_focus(),
        }
    }

    fn move_up(&mut self) {
        match self.state.focus {
            Panel::Sinks => {
                if self.state.daemon_state.selected_sink > 0 {
                    self.state.daemon_state.selected_sink -= 1;
                    let api = self.protocol_api.clone();
                    let idx = self.state.daemon_state.selected_sink;
                    tokio::spawn(async move {
                        let _ = api.select_sink(idx).await;
                    });
                }
            }
            Panel::Songs => {
                if self.state.daemon_state.selected_song > 0 {
                    self.state.daemon_state.selected_song -= 1;
                    let api = self.protocol_api.clone();
                    let idx = self.state.daemon_state.selected_song;
                    tokio::spawn(async move {
                        let _ = api.select_song(idx).await;
                    });
                    #[cfg(feature = "transcriber")]
                    {
                        self.state.selected_word_binding = 0;
                    }
                }
            }
            Panel::AudioFx => {
                if self.state.selected_fx > 0 {
                    self.state.selected_fx -= 1;
                }
            }
            #[cfg(feature = "transcriber")]
            Panel::WordBindings => {
                if self.state.selected_word_binding > 0 {
                    self.state.selected_word_binding -= 1;
                }
            }
            _ => {}
        }
    }

    fn move_down(&mut self) {
        match self.state.focus {
            Panel::Sinks => {
                if !self.state.daemon_state.sinks.is_empty()
                    && self.state.daemon_state.selected_sink
                        < self.state.daemon_state.sinks.len() - 1
                {
                    self.state.daemon_state.selected_sink += 1;
                    let api = self.protocol_api.clone();
                    let idx = self.state.daemon_state.selected_sink;
                    tokio::spawn(async move {
                        let _ = api.select_sink(idx).await;
                    });
                }
            }
            Panel::Songs => {
                if !self.state.daemon_state.songs.is_empty()
                    && self.state.daemon_state.selected_song
                        < self.state.daemon_state.songs.len() - 1
                {
                    self.state.daemon_state.selected_song += 1;
                    let api = self.protocol_api.clone();
                    let idx = self.state.daemon_state.selected_song;
                    tokio::spawn(async move {
                        let _ = api.select_song(idx).await;
                    });
                    #[cfg(feature = "transcriber")]
                    {
                        self.state.selected_word_binding = 0;
                    }
                }
            }
            Panel::AudioFx => {
                if self.state.selected_fx < 1 {
                    self.state.selected_fx += 1;
                }
            }
            #[cfg(feature = "transcriber")]
            Panel::WordBindings => {
                let count = self.bindings_for_selected_song().len();
                if count > 0 && self.state.selected_word_binding < count - 1 {
                    self.state.selected_word_binding += 1;
                }
            }
            _ => {}
        }
    }

    fn activate(&mut self) {
        match self.state.focus {
            Panel::AddButton => {
                self.state.file_browser = Some(FileBrowser::new());
            }
            Panel::Songs => {
                let api = self.protocol_api.clone();
                tokio::spawn(async move {
                    let _ = api.play().await;
                });
            }
            #[cfg(feature = "transcriber")]
            Panel::WordDetectorButton => {
                self.activate_word_detector();
            }
            _ => {}
        }
    }

    #[cfg(feature = "transcriber")]
    fn activate_word_detector(&mut self) {
        match &self.state.daemon_state.word_detector_status {
            WordDetectorStatus::Unavailable | WordDetectorStatus::DownloadFailed(_) => {
                let api = self.protocol_api.clone();
                tokio::spawn(async move {
                    let _ = api.start_model_download().await;
                });
                self.state.status_message = Some("Starting model download...".to_string());
            }
            WordDetectorStatus::Downloading => {
                self.state.status_message = Some("Model download in progress...".to_string());
            }
            WordDetectorStatus::Ready => {
                // Open source selection overlay
                self.state.transcriber_overlay =
                    Some(TranscriberOverlay::SelectSource { selected: 0 });
            }
            WordDetectorStatus::Running => {
                // Open overlay to add more mappings or stop
                self.state.transcriber_overlay =
                    Some(TranscriberOverlay::SelectSource { selected: 0 });
            }
        }
    }

    fn delete_selected(&mut self) {
        match self.state.focus {
            Panel::Songs => {
                if !self.state.daemon_state.songs.is_empty() {
                    let api = self.protocol_api.clone();
                    let idx = self.state.daemon_state.selected_song;
                    tokio::spawn(async move {
                        let _ = api.remove_song(idx).await;
                    });
                }
            }
            #[cfg(feature = "transcriber")]
            Panel::WordBindings => {
                let bindings = self.bindings_for_selected_song();
                let count = bindings.len();
                if let Some(&(global_idx, _)) = bindings.get(self.state.selected_word_binding) {
                    drop(bindings);
                    let api = self.protocol_api.clone();
                    tokio::spawn(async move {
                        let _ = api.remove_word_mapping(global_idx).await;
                    });
                    if self.state.selected_word_binding > 0
                        && self.state.selected_word_binding >= count - 1
                    {
                        self.state.selected_word_binding -= 1;
                    }
                }
            }
            _ => {}
        }
    }

    #[cfg(feature = "transcriber")]
    pub fn bindings_for_selected_song(&self) -> Vec<(usize, &crate::protocol::WordMapping)> {
        if self.state.daemon_state.songs.is_empty() {
            return Vec::new();
        }
        let selected_path =
            &self.state.daemon_state.songs[self.state.daemon_state.selected_song].path;
        self.state
            .daemon_state
            .word_mappings
            .iter()
            .enumerate()
            .filter(|(_, wm)| wm.song_path == *selected_path)
            .collect()
    }
}

async fn connect_to_daemon() -> Result<UnixStream> {
    let path = socket_path();
    UnixStream::connect(&path)
        .await
        .with_context(|| format!("Cannot connect to daemon at {}", path.display()))
}

fn spawn_daemon() -> Result<()> {
    let exe = std::env::current_exe().context("Cannot determine own executable path")?;
    let log_file = crate::log::open_log_file();
    let stderr_cfg = match log_file {
        Some(f) => std::process::Stdio::from(f),
        None => std::process::Stdio::null(),
    };
    std::process::Command::new(exe)
        .arg("daemon")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(stderr_cfg)
        .spawn()
        .context("Failed to spawn daemon process")?;
    Ok(())
}

fn setup_terminal() -> Result<Terminal<CrosstermBackend<io::Stdout>>> {
    terminal::enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, terminal::EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let terminal = Terminal::new(backend)?;
    Ok(terminal)
}

fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>) -> Result<()> {
    terminal::disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        terminal::LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;
    Ok(())
}

async fn run_tui_async(app: &mut ClientApp, daemon_api: Arc<dyn PlentyAPI>) -> Result<()> {
    use crate::event::DaemonEventStream;
    use crossterm::event::EventStream;
    use futures::StreamExt;

    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = terminal::disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            terminal::LeaveAlternateScreen,
            DisableMouseCapture
        );
        original_hook(info);
    }));

    let mut terminal = setup_terminal()?;
    terminal.draw(|f| crate::ui::draw(f, &mut app.state))?;

    let mut ui_events = EventStream::new();
    let mut daemon_events = DaemonEventStream::new(daemon_api);

    loop {
        // Using the crossterm:::EventStream and DaemonEventStream
        // we can wait for new user interaction events here,
        // let the app generate the new state and then feed the UI with this new state.
        tokio::select! {
            Some(ui_result) = ui_events.next() => {
                match ui_result {
                    Ok(event) => {
                        app.handle_event(AppEvent::UIEvent(event));
                        terminal.draw(|f| crate::ui::draw(f, &mut app.state))?;
                    }
                    Err(e) => {
                        eprintln!("Error reading UI event: {}", e);
                        break;
                    }
                }
            }

            Some(daemon_event) = daemon_events.next() => {
                app.handle_event(AppEvent::DaemonEvent(daemon_event));
                terminal.draw(|f| crate::ui::draw(f, &mut app.state))?;
            }

            else => break,
        }

        if app.state.should_quit {
            break;
        }
    }

    restore_terminal(&mut terminal)?;
    Ok(())
}

pub async fn run_or_start_async() -> Result<()> {
    let stream = match connect_to_daemon().await {
        Ok(s) => s,
        Err(_) => {
            spawn_daemon()?;
            let path = socket_path();
            let mut connected = None;
            for _ in 0..50 {
                tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
                if let Ok(s) = UnixStream::connect(&path).await {
                    connected = Some(s);
                    break;
                }
            }
            connected.context("Daemon did not start in time")?
        }
    };

    let api: Arc<dyn PlentyAPI> = Arc::new(PlentyAPIImpl::new(stream));

    let initial_event = api
        .get_daemon_event()
        .await
        .context("Failed to receive initial state from daemon")?;

    let state = match initial_event {
        Some(DaemonEvent::State(s)) => s,
        other => anyhow::bail!("Expected State event from daemon, got {:?}", other),
    };

    let mut app = ClientApp::new_with_state(api.clone(), state)?;
    run_tui_async(&mut app, api).await
}

pub async fn send_stop() -> Result<()> {
    let stream = connect_to_daemon().await.context("No daemon is running")?;
    let api: Arc<dyn PlentyAPI> = Arc::new(PlentyAPIImpl::new(stream));

    // Must read the initial State the daemon sends on connect,
    // otherwise the daemon's handle_new_client bails before spawning
    // the reader thread and our Quit command is never processed.
    let _initial = api
        .get_daemon_event()
        .await
        .context("Failed to receive initial state from daemon")?;

    api.quit().await.context("Failed to send quit command")?;

    println!("Sent stop signal to daemon.");
    Ok(())
}
