use crate::audio_cache::AudioCache;
use crate::daemon_state::{DaemonCoreState, SideEffect, Song};
use crate::pipewire::{PwCommand, PwEvent};
use crate::protocol::{ClientCommand, DaemonEvent, DaemonState, PlaybackInfo};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const MAX_CONCURRENT_PLAYBACKS: usize = 4;

#[cfg(feature = "transcriber")]
use crate::protocol::{WordDetectorStatus, WordMapping};

// Re-export Song from daemon_state
pub use crate::daemon_state::Song as SongReexport;

struct PlaybackHandle {
    start_time: Instant,
    duration: f32,
    song_path: String,
    song_name: String,
    cancel: Arc<AtomicBool>,
}

#[derive(Serialize, Deserialize, Default)]
struct Config {
    songs: Vec<String>,
    #[serde(default = "default_volume")]
    volume: f32,
    #[serde(default = "default_comfort_noise")]
    comfort_noise: f32,
    #[serde(default = "default_eq_mid_boost")]
    eq_mid_boost: f32,
    #[cfg(feature = "transcriber")]
    #[serde(default)]
    word_mappings: Vec<WordMappingConfig>,
}

fn default_volume() -> f32 { 100.0 }
fn default_comfort_noise() -> f32 { 0.01 }
fn default_eq_mid_boost() -> f32 { 1.5 }

#[cfg(feature = "transcriber")]
#[derive(Serialize, Deserialize, Clone)]
struct WordMappingConfig {
    word: String,
    song_path: String,
    #[serde(default)]
    source_description: String,
    #[serde(default)]
    output_description: String,
}

impl Config {
    fn path() -> PathBuf {
        let mut p = dirs_fallback_config_dir();
        p.push("plentysound");
        p.push("config.yaml");
        p
    }

    fn load() -> Self {
        let path = Self::path();
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_yaml::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save(&self) {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(yaml) = serde_yaml::to_string(self) {
            let _ = std::fs::write(&path, yaml);
        }
    }
}

fn dirs_fallback_config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME") {
        PathBuf::from(dir)
    } else if let Some(home) = std::env::var_os("HOME") {
        PathBuf::from(home).join(".config")
    } else {
        PathBuf::from(".config")
    }
}

pub struct DaemonApp {
    pub core: DaemonCoreState,
    pub pw_cmd_tx: Sender<PwCommand>,
    pub pw_evt_rx: Receiver<PwEvent>,
    pub audio_cache: AudioCache,
    pub next_playback_id: Arc<AtomicU64>,
    pub active_playbacks: Arc<Mutex<HashMap<u64, PlaybackHandle>>>,
    #[cfg(feature = "transcriber")]
    pub detector_stop_tx: Option<std::sync::mpsc::Sender<()>>,
    #[cfg(feature = "transcriber")]
    pub detector_match_rx: Option<std::sync::mpsc::Receiver<String>>,
}

impl DaemonApp {
    pub fn new() -> Self {
        // Create placeholder channels - will be replaced by start_pipewire()
        let (cmd_tx, _) = std::sync::mpsc::channel();
        let (_, evt_rx) = std::sync::mpsc::channel();

        let config = Config::load();
        let songs: Vec<Song> = config
            .songs
            .iter()
            .filter_map(|p| {
                let path = PathBuf::from(p);
                if path.exists() {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.display().to_string());
                    Some(Song { path, name })
                } else {
                    None
                }
            })
            .collect();

        #[cfg(feature = "transcriber")]
        let word_mappings = Self::load_word_mappings(&config, &songs);
        #[cfg(feature = "transcriber")]
        crate::log::log_info(format!("Loaded {} word mappings from config", word_mappings.len()));

        #[cfg(feature = "transcriber")]
        let word_detector_status = if crate::protocol::model_path().exists() {
            WordDetectorStatus::Ready
        } else {
            WordDetectorStatus::Unavailable
        };

        let audio_cache = AudioCache::new(200).expect("Failed to create audio cache");

        #[allow(unused_mut)]
        let mut core = DaemonCoreState::new(
            songs,
            config.volume,
            config.comfort_noise,
            config.eq_mid_boost,
        );
        #[cfg(feature = "transcriber")]
        {
            core.word_mappings = word_mappings;
            core.word_detector_status = word_detector_status;
        }

        DaemonApp {
            core,
            pw_cmd_tx: cmd_tx,
            pw_evt_rx: evt_rx,
            audio_cache,
            next_playback_id: Arc::new(AtomicU64::new(0)),
            active_playbacks: Arc::new(Mutex::new(HashMap::new())),
            #[cfg(feature = "transcriber")]
            detector_stop_tx: None,
            #[cfg(feature = "transcriber")]
            detector_match_rx: None,
        }
    }

    /// Explicitly start the PipeWire thread
    /// Must be called after new() to establish PipeWire connection
    pub fn start_pipewire(&mut self) {
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel();
        let (evt_tx, evt_rx) = std::sync::mpsc::channel();

        crate::pipewire::spawn_pw_thread(cmd_rx, evt_tx);

        self.pw_cmd_tx = cmd_tx;
        self.pw_evt_rx = evt_rx;
    }

    #[cfg(feature = "transcriber")]
    fn load_word_mappings(config: &Config, songs: &[Song]) -> Vec<WordMapping> {
        config
            .word_mappings
            .iter()
            .filter_map(|wm| {
                let song = songs
                    .iter()
                    .find(|s| s.path.display().to_string() == wm.song_path)?;
                Some(WordMapping {
                    word: wm.word.clone(),
                    song_name: song.name.clone(),
                    song_path: wm.song_path.clone(),
                    source_description: wm.source_description.clone(),
                    output_description: wm.output_description.clone(),
                })
            })
            .collect()
    }

    fn save_config(&self) {
        let config = Config {
            songs: self
                .core
                .songs
                .iter()
                .map(|s| s.path.display().to_string())
                .collect(),
            volume: self.core.volume,
            comfort_noise: self.core.comfort_noise,
            eq_mid_boost: self.core.eq_mid_boost,
            #[cfg(feature = "transcriber")]
            word_mappings: self
                .core
                .word_mappings
                .iter()
                .map(|wm| WordMappingConfig {
                    word: wm.word.clone(),
                    song_path: wm.song_path.clone(),
                    source_description: wm.source_description.clone(),
                    output_description: wm.output_description.clone(),
                })
                .collect(),
        };
        config.save();
    }

    pub fn process_pw_events(&mut self) -> Vec<DaemonEvent> {
        let mut events = Vec::new();
        while let Ok(evt) = self.pw_evt_rx.try_recv() {
            match evt {
                PwEvent::SinksUpdated(new_sinks) => {
                    events.extend(self.core.apply_sinks_update(new_sinks));
                }
                PwEvent::PlaybackFinished => {
                    events.extend(self.core.apply_playback_finished());
                }
            }
        }
        events
    }

    pub fn apply_command(&mut self, cmd: ClientCommand) -> Vec<DaemonEvent> {
        // Pre-validate: GetState needs snapshot with active_playbacks
        if matches!(cmd, ClientCommand::GetState) {
            return vec![DaemonEvent::State(self.snapshot())];
        }

        // Pre-validate: AddSong needs filesystem check
        if let ClientCommand::AddSong(ref path_str) = cmd {
            let path = PathBuf::from(path_str);
            if !path.exists() {
                return vec![];
            }
        }

        let (mut events, side_effects) = self.core.apply_command(cmd);

        for effect in side_effects {
            match effect {
                SideEffect::SaveConfig => {
                    self.save_config();
                }
                SideEffect::RefreshSinks => {
                    let _ = self.pw_cmd_tx.send(PwCommand::ListSinks);
                }
                SideEffect::PlaySong => {
                    let play_events = self.play_selected_song();
                    events.extend(play_events);
                }
                SideEffect::StopPlayback(id) => {
                    let stop_events = self.stop_playback(id);
                    events.extend(stop_events);
                }
                #[cfg(feature = "transcriber")]
                SideEffect::StartDetector(node_id) => {
                    self.start_detector(node_id);
                    events.push(DaemonEvent::WordDetectorStatusChanged(
                        self.core.word_detector_status.clone(),
                    ));
                }
                #[cfg(feature = "transcriber")]
                SideEffect::StopDetector => {
                    self.stop_detector();
                    events.push(DaemonEvent::WordDetectorStatusChanged(
                        self.core.word_detector_status.clone(),
                    ));
                }
            }
        }

        events
    }

    pub fn snapshot(&self) -> DaemonState {
        let active_playbacks = self.active_playbacks.lock().unwrap()
            .iter()
            .map(|(id, handle)| {
                let elapsed = handle.start_time.elapsed().as_secs_f32();
                PlaybackInfo {
                    song_path: handle.song_path.clone(),
                    song_name: handle.song_name.clone(),
                    duration_seconds: handle.duration,
                    elapsed_seconds: elapsed,
                    playback_id: *id,
                }
            })
            .collect();

        DaemonState {
            sinks: self.core.sinks_to_info(),
            songs: self.core.songs_to_info(),
            selected_sink: self.core.selected_sink,
            selected_song: self.core.selected_song,
            volume: self.core.volume,
            comfort_noise: self.core.comfort_noise,
            eq_mid_boost: self.core.eq_mid_boost,
            now_playing: self.core.now_playing.clone(),
            active_playbacks,
            #[cfg(feature = "transcriber")]
            word_detector_status: self.core.word_detector_status.clone(),
            #[cfg(feature = "transcriber")]
            word_mappings: self.core.word_mappings.clone(),
        }
    }

    fn play_selected_song(&mut self) -> Vec<DaemonEvent> {
        if self.core.songs.is_empty() || self.core.sinks.is_empty() {
            return vec![];
        }

        let song_path_buf = self.core.songs[self.core.selected_song].path.clone();
        let song_name = self.core.songs[self.core.selected_song].name.clone();
        let song_path = song_path_buf.display().to_string();

        // Enforce max concurrent playbacks before starting a new one
        let mut events = self.enforce_max_playbacks();

        // Start new playback using audio cache
        let sink_id = self.core.sinks[self.core.selected_sink].id;
        let sink_kind = self.core.sinks[self.core.selected_sink].kind;
        let sink_name = self.core.sinks[self.core.selected_sink].name.clone();

        match self.audio_cache.get_or_process(&song_path_buf) {
            Ok(cached_audio) => {
                let playback_id = self.next_playback_id.fetch_add(1, Ordering::SeqCst);
                let cached_audio = Arc::new(cached_audio);
                let cancel = Arc::new(AtomicBool::new(false));

                let playback_info = PlaybackInfo {
                    song_path: song_path.clone(),
                    song_name: song_name.clone(),
                    duration_seconds: cached_audio.duration_seconds,
                    elapsed_seconds: 0.0,
                    playback_id,
                };

                // Send to PipeWire to play
                self.core.now_playing = Some(song_name.clone());
                let _ = self.pw_cmd_tx.send(PwCommand::Play {
                    sink_id,
                    kind: sink_kind,
                    node_name: sink_name,
                    cached_audio: cached_audio.clone(),
                    sample_rate: cached_audio.sample_rate,
                    channels: cached_audio.channels,
                    volume: self.core.volume,
                    comfort_noise: self.core.comfort_noise,
                    eq_mid_boost: self.core.eq_mid_boost,
                    cancel: cancel.clone(),
                });

                // track current playing song
                self.active_playbacks.lock().unwrap().insert(playback_id, PlaybackHandle {
                    start_time: Instant::now(),
                    duration: cached_audio.duration_seconds,
                    song_path: song_path.clone(),
                    song_name: song_name.clone(),
                    cancel,
                });

                events.push(DaemonEvent::NowPlaying(self.core.now_playing.clone()));
                events.push(DaemonEvent::PlaybackStarted(playback_info));
                events
            }
            Err(e) => {
                crate::log::log_error(format!("Failed to process {}: {e}", song_name));
                events
            }
        }
    }

    fn stop_playback(&mut self, playback_id: u64) -> Vec<DaemonEvent> {
        if let Some(handle) = self.active_playbacks.lock().unwrap().remove(&playback_id) {
            handle.cancel.store(true, Ordering::SeqCst);
            self.core.now_playing = None;
            vec![
                DaemonEvent::PlaybackStopped(playback_id),
                DaemonEvent::NowPlaying(None),
            ]
        } else {
            vec![]
        }
    }

    fn enforce_max_playbacks(&mut self) -> Vec<DaemonEvent> {
        let mut events = Vec::new();
        let mut playbacks = self.active_playbacks.lock().unwrap();

        while playbacks.len() >= MAX_CONCURRENT_PLAYBACKS {
            let oldest_id = playbacks
                .iter()
                .min_by_key(|(_, h)| h.start_time)
                .map(|(id, _)| *id);

            if let Some(id) = oldest_id {
                if let Some(handle) = playbacks.remove(&id) {
                    handle.cancel.store(true, Ordering::SeqCst);
                    events.push(DaemonEvent::PlaybackStopped(id));
                }
            } else {
                break;
            }
        }

        events
    }

    pub fn poll_playback_progress(&self) -> Vec<DaemonEvent> {
        let mut events = Vec::new();
        let mut playbacks = self.active_playbacks.lock().unwrap();

        playbacks.retain(|id, handle| {
            let elapsed = handle.start_time.elapsed().as_secs_f32();

            if elapsed >= handle.duration {
                events.push(DaemonEvent::PlaybackStopped(*id));
                false
            } else {
                if elapsed.fract() < 0.1 || elapsed < 0.1 {
                    events.push(DaemonEvent::PlaybackProgress(*id, elapsed));
                }
                true
            }
        });

        events
    }

    #[cfg(feature = "transcriber")]
    pub fn play_song_by_path(&mut self, song_path: &str) -> Vec<DaemonEvent> {
        let song_idx = self
            .core
            .songs
            .iter()
            .position(|s| s.path.display().to_string() == song_path);
        if let Some(idx) = song_idx {
            self.core.selected_song = idx;
            self.play_selected_song()
        } else {
            vec![]
        }
    }

    #[cfg(feature = "transcriber")]
    pub fn try_autostart_detector(&mut self) {
        if self.core.word_detector_status != WordDetectorStatus::Ready {
            return;
        }
        if self.core.word_mappings.is_empty() || self.core.sinks.is_empty() {
            return;
        }
        if self.detector_stop_tx.is_some() {
            return;
        }

        let saved_desc = self.core.word_mappings.iter()
            .map(|wm| wm.source_description.as_str())
            .find(|d| !d.is_empty());

        let input_node = if let Some(desc) = saved_desc {
            self.core.sinks.iter()
                .find(|s| s.kind == crate::pipewire::DeviceKind::Input && s.description == desc)
                .or_else(|| self.core.sinks.iter().find(|s| s.kind == crate::pipewire::DeviceKind::Input))
        } else {
            self.core.sinks.iter().find(|s| s.kind == crate::pipewire::DeviceKind::Input)
        };

        if let Some(node) = input_node {
            let node_id = node.id;
            crate::log::log_info(format!(
                "Auto-starting detector with input node {} ({})",
                node_id, node.description
            ));
            self.start_detector(node_id);
        }
    }

    #[cfg(feature = "transcriber")]
    fn start_detector(&mut self, node_id: u32) {
        crate::log::log_info(format!("start_detector called with node_id={}", node_id));
        self.stop_detector();

        let model = crate::protocol::model_path();
        let model_str = model.display().to_string();
        let keywords: Vec<String> = self.core.word_mappings.iter().map(|wm| wm.word.clone()).collect();

        if keywords.is_empty() {
            crate::log::log_info("start_detector: no keywords, returning".to_string());
            return;
        }

        crate::log::log_info(format!(
            "Starting detector: model={}, keywords={:?}, node={}",
            model_str, keywords, node_id
        ));

        let (stop_tx, stop_rx) = std::sync::mpsc::channel();
        let (match_tx, match_rx) = std::sync::mpsc::channel();

        self.detector_stop_tx = Some(stop_tx);
        self.detector_match_rx = Some(match_rx);
        self.core.word_detector_status = WordDetectorStatus::Running;

        std::thread::spawn(move || {
            crate::log::log_info("Detector thread started".to_string());
            if let Err(e) = plentysound_transcriber::detector::run_detector(
                &model_str,
                &keywords,
                node_id,
                stop_rx,
                move |word| {
                    crate::log::log_info(format!("Detector matched word: \"{}\"", word));
                    let _ = match_tx.send(word);
                },
                |msg| {
                    crate::log::log_info(msg.to_string());
                },
            ) {
                crate::log::log_error(format!("Detector error: {e:#}"));
            }
            crate::log::log_info("Detector thread exiting".to_string());
        });
    }

    #[cfg(feature = "transcriber")]
    fn stop_detector(&mut self) {
        crate::log::log_info("stop_detector called".to_string());
        if let Some(tx) = self.detector_stop_tx.take() {
            let _ = tx.send(());
        }
        self.detector_match_rx = None;
        if self.core.word_detector_status == WordDetectorStatus::Running {
            self.core.word_detector_status = WordDetectorStatus::Ready;
        }
    }

    #[cfg(feature = "transcriber")]
    pub fn poll_detector_matches(&mut self) -> Vec<DaemonEvent> {
        let words: Vec<String> = self
            .detector_match_rx
            .as_ref()
            .map(|rx| {
                let mut v = Vec::new();
                while let Ok(word) = rx.try_recv() {
                    v.push(word);
                }
                v
            })
            .unwrap_or_default();

        let mut events = Vec::new();
        for word in words {
            let mapping = self
                .core
                .word_mappings
                .iter()
                .find(|wm| wm.word == word)
                .cloned();
            if let Some(mapping) = mapping {
                let mut play_events = self.play_song_by_path(&mapping.song_path);
                events.append(&mut play_events);
                events.push(DaemonEvent::WordDetected(word));
            }
        }
        events
    }
}
