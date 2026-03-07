use crate::audio_cache::AudioCache;
use crate::pipewire::{DeviceKind, PwCommand, PwEvent, PwSink};
use crate::protocol::{ClientCommand, DaemonEvent, DaemonState, PlaybackInfo, SinkInfo, SongInfo};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[cfg(feature = "transcriber")]
use crate::protocol::{WordDetectorStatus, WordMapping};

#[derive(Debug, Clone)]
pub struct Song {
    pub path: PathBuf,
    pub name: String,
}

struct PlaybackHandle {
    start_time: Instant,
    duration: f32,
    song_path: String,
    song_name: String,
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

fn default_volume() -> f32 { 1.0 }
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
    pub sinks: Vec<PwSink>,
    pub selected_sink: usize,
    pub songs: Vec<Song>,
    pub selected_song: usize,
    pub volume: f32,
    pub comfort_noise: f32,
    pub eq_mid_boost: f32,
    pub now_playing: Option<String>,
    pub pw_cmd_tx: Sender<PwCommand>,
    pub pw_evt_rx: Receiver<PwEvent>,
    pub audio_cache: AudioCache,
    pub next_playback_id: Arc<AtomicU64>,
    pub active_playbacks: Arc<Mutex<HashMap<u64, PlaybackHandle>>>,
    #[cfg(feature = "transcriber")]
    pub word_mappings: Vec<WordMapping>,
    #[cfg(feature = "transcriber")]
    pub word_detector_status: WordDetectorStatus,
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

        DaemonApp {
            sinks: Vec::new(),
            selected_sink: 0,
            songs,
            selected_song: 0,
            volume: config.volume,
            comfort_noise: config.comfort_noise,
            eq_mid_boost: config.eq_mid_boost,
            now_playing: None,
            pw_cmd_tx: cmd_tx,
            pw_evt_rx: evt_rx,
            audio_cache,
            next_playback_id: Arc::new(AtomicU64::new(0)),
            active_playbacks: Arc::new(Mutex::new(HashMap::new())),
            #[cfg(feature = "transcriber")]
            word_mappings,
            #[cfg(feature = "transcriber")]
            word_detector_status,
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
                .songs
                .iter()
                .map(|s| s.path.display().to_string())
                .collect(),
            volume: self.volume,
            comfort_noise: self.comfort_noise,
            eq_mid_boost: self.eq_mid_boost,
            #[cfg(feature = "transcriber")]
            word_mappings: self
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
                    self.sinks = new_sinks;
                    if self.selected_sink >= self.sinks.len() && !self.sinks.is_empty() {
                        self.selected_sink = self.sinks.len() - 1;
                    }
                    events.push(DaemonEvent::SinksUpdated(self.sinks_to_info()));
                }
                PwEvent::PlaybackFinished => {
                    self.now_playing = None;
                    events.push(DaemonEvent::PlaybackFinished);
                    events.push(DaemonEvent::NowPlaying(None));
                }
            }
        }
        events
    }

    pub fn apply_command(&mut self, cmd: ClientCommand) -> Vec<DaemonEvent> {
        match cmd {
            ClientCommand::GetState => {
                vec![DaemonEvent::State(self.snapshot())]
            }
            ClientCommand::SelectSink(idx) => {
                if idx < self.sinks.len() {
                    self.selected_sink = idx;
                }
                vec![DaemonEvent::State(self.snapshot())]
            }
            ClientCommand::SelectSong(idx) => {
                if idx < self.songs.len() {
                    self.selected_song = idx;
                }
                vec![DaemonEvent::State(self.snapshot())]
            }
            ClientCommand::Play => {
                let mut events = self.play_selected_song();
                events.push(DaemonEvent::NowPlaying(self.now_playing.clone()));
                events
            }
            ClientCommand::SetVolume(v) => {
                self.volume = v.clamp(0.0, 5.0);
                self.save_config();
                vec![DaemonEvent::State(self.snapshot())]
            }
            ClientCommand::SetComfortNoise(v) => {
                self.comfort_noise = v.clamp(0.0, 0.05);
                self.save_config();
                vec![DaemonEvent::State(self.snapshot())]
            }
            ClientCommand::SetEqMidBoost(v) => {
                self.eq_mid_boost = v.clamp(0.0, 3.0);
                self.save_config();
                vec![DaemonEvent::State(self.snapshot())]
            }
            ClientCommand::AddSong(path_str) => {
                let path = PathBuf::from(&path_str);
                if path.exists() {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.display().to_string());
                    self.songs.push(Song { path, name });
                    self.save_config();
                }
                vec![DaemonEvent::State(self.snapshot())]
            }
            ClientCommand::RemoveSong(idx) => {
                if idx < self.songs.len() {
                    self.songs.remove(idx);
                    if self.selected_song >= self.songs.len() && !self.songs.is_empty() {
                        self.selected_song = self.songs.len() - 1;
                    }
                    self.save_config();
                }
                vec![DaemonEvent::State(self.snapshot())]
            }
            ClientCommand::RefreshSinks => {
                let _ = self.pw_cmd_tx.send(PwCommand::ListSinks);
                vec![]
            }
            ClientCommand::Quit => {
                vec![DaemonEvent::Shutdown]
            }
            #[cfg(feature = "transcriber")]
            ClientCommand::StartModelDownload => {
                self.word_detector_status = WordDetectorStatus::Downloading;
                vec![DaemonEvent::State(self.snapshot())]
            }
            #[cfg(feature = "transcriber")]
            ClientCommand::AddWordMapping { word, song_index, source_description, output_description } => {
                if song_index < self.songs.len() {
                    let song = &self.songs[song_index];
                    self.word_mappings.push(WordMapping {
                        word,
                        song_name: song.name.clone(),
                        song_path: song.path.display().to_string(),
                        source_description,
                        output_description,
                    });
                    self.save_config();
                }
                vec![DaemonEvent::State(self.snapshot())]
            }
            #[cfg(feature = "transcriber")]
            ClientCommand::RemoveWordMapping(idx) => {
                if idx < self.word_mappings.len() {
                    self.word_mappings.remove(idx);
                    self.save_config();
                }
                vec![DaemonEvent::State(self.snapshot())]
            }
            #[cfg(feature = "transcriber")]
            ClientCommand::StartWordDetector(node_id) => {
                self.start_detector(node_id);
                vec![DaemonEvent::State(self.snapshot())]
            }
            #[cfg(feature = "transcriber")]
            ClientCommand::StopWordDetector => {
                self.stop_detector();
                vec![DaemonEvent::State(self.snapshot())]
            }
            #[cfg(feature = "transcriber")]
            ClientCommand::ModelDownloadComplete => {
                crate::log::log_info("ModelDownloadComplete: setting status to Ready".to_string());
                self.word_detector_status = WordDetectorStatus::Ready;
                let snap = self.snapshot();
                crate::log::log_info(format!(
                    "ModelDownloadComplete: snapshot status = {:?}",
                    snap.word_detector_status
                ));
                vec![DaemonEvent::State(snap)]
            }
            #[cfg(feature = "transcriber")]
            ClientCommand::ModelDownloadFailed(msg) => {
                self.word_detector_status = WordDetectorStatus::DownloadFailed(msg);
                vec![DaemonEvent::State(self.snapshot())]
            }
        }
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
            sinks: self.sinks_to_info(),
            songs: self
                .songs
                .iter()
                .map(|s| SongInfo {
                    path: s.path.display().to_string(),
                    name: s.name.clone(),
                })
                .collect(),
            selected_sink: self.selected_sink,
            selected_song: self.selected_song,
            volume: self.volume,
            comfort_noise: self.comfort_noise,
            eq_mid_boost: self.eq_mid_boost,
            now_playing: self.now_playing.clone(),
            active_playbacks,
            #[cfg(feature = "transcriber")]
            word_detector_status: self.word_detector_status.clone(),
            #[cfg(feature = "transcriber")]
            word_mappings: self.word_mappings.clone(),
        }
    }

    fn sinks_to_info(&self) -> Vec<SinkInfo> {
        self.sinks
            .iter()
            .map(|s| SinkInfo {
                id: s.id,
                name: s.name.clone(),
                description: s.description.clone(),
                kind: match s.kind {
                    DeviceKind::Output => "Output".to_string(),
                    DeviceKind::Input => "Input".to_string(),
                },
            })
            .collect()
    }

    fn play_selected_song(&mut self) -> Vec<DaemonEvent> {
        if self.songs.is_empty() || self.sinks.is_empty() {
            return vec![];
        }

        let song = &self.songs[self.selected_song];
        let song_path = song.path.display().to_string();

        // Check if already playing - if so, stop it (toggle behavior)
        let existing_id = self.active_playbacks.lock().unwrap()
            .iter()
            .find(|(_, pb)| pb.song_path == song_path)
            .map(|(id, _)| *id);

        if let Some(id) = existing_id {
            return self.stop_playback(id);
        }

        // Start new playback using audio cache
        let sink = &self.sinks[self.selected_sink];

        match self.audio_cache.get_or_process(&song.path) {
            Ok(cached_audio) => {
                let playback_id = self.next_playback_id.fetch_add(1, Ordering::SeqCst);

                let playback_info = PlaybackInfo {
                    song_path: song_path.clone(),
                    song_name: song.name.clone(),
                    duration_seconds: cached_audio.duration_seconds,
                    elapsed_seconds: 0.0,
                    playback_id,
                };

                // Send to PipeWire
                self.now_playing = Some(song.name.clone());
                let _ = self.pw_cmd_tx.send(PwCommand::Play {
                    sink_id: sink.id,
                    kind: sink.kind,
                    node_name: sink.name.clone(),
                    samples: cached_audio.samples_vec(),
                    sample_rate: cached_audio.sample_rate,
                    channels: cached_audio.channels,
                    volume: self.volume,
                    comfort_noise: self.comfort_noise,
                    eq_mid_boost: self.eq_mid_boost,
                });

                // Track playback
                self.active_playbacks.lock().unwrap().insert(playback_id, PlaybackHandle {
                    start_time: Instant::now(),
                    duration: cached_audio.duration_seconds,
                    song_path: song_path.clone(),
                    song_name: song.name.clone(),
                });

                vec![DaemonEvent::PlaybackStarted(playback_info)]
            }
            Err(e) => {
                crate::log::log_error(format!("Failed to process {}: {e}", song.name));
                vec![]
            }
        }
    }

    fn stop_playback(&mut self, playback_id: u64) -> Vec<DaemonEvent> {
        if self.active_playbacks.lock().unwrap().remove(&playback_id).is_some() {
            // Clear now_playing if this was the current song
            // Note: This is simplified - in a real multi-playback scenario,
            // we might track which playback is "current" more carefully
            self.now_playing = None;
            vec![
                DaemonEvent::PlaybackStopped(playback_id),
                DaemonEvent::NowPlaying(None),
            ]
        } else {
            vec![]
        }
    }

    pub fn poll_playback_progress(&self) -> Vec<DaemonEvent> {
        let mut events = Vec::new();
        let mut playbacks = self.active_playbacks.lock().unwrap();

        playbacks.retain(|id, handle| {
            let elapsed = handle.start_time.elapsed().as_secs_f32();

            if elapsed >= handle.duration {
                // Playback finished
                events.push(DaemonEvent::PlaybackStopped(*id));
                false  // Remove from active list
            } else {
                // Still playing - emit progress (only every ~100ms to reduce events)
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
            .songs
            .iter()
            .position(|s| s.path.display().to_string() == song_path);
        if let Some(idx) = song_idx {
            self.selected_song = idx;
            self.play_selected_song()
        } else {
            vec![]
        }
    }

    /// Try to auto-start the detector if the model is ready, there are word
    /// mappings, and we can find a matching input source among discovered sinks.
    #[cfg(feature = "transcriber")]
    pub fn try_autostart_detector(&mut self) {
        if self.word_detector_status != WordDetectorStatus::Ready {
            return;
        }
        if self.word_mappings.is_empty() || self.sinks.is_empty() {
            return;
        }
        // Already running
        if self.detector_stop_tx.is_some() {
            return;
        }

        // Try to match the source_description from the first mapping that has one
        let saved_desc = self.word_mappings.iter()
            .map(|wm| wm.source_description.as_str())
            .find(|d| !d.is_empty());

        let input_node = if let Some(desc) = saved_desc {
            // Prefer the saved source
            self.sinks.iter()
                .find(|s| s.kind == crate::pipewire::DeviceKind::Input && s.description == desc)
                .or_else(|| self.sinks.iter().find(|s| s.kind == crate::pipewire::DeviceKind::Input))
        } else {
            // Fallback: first available input
            self.sinks.iter().find(|s| s.kind == crate::pipewire::DeviceKind::Input)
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
        let keywords: Vec<String> = self.word_mappings.iter().map(|wm| wm.word.clone()).collect();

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
        self.word_detector_status = WordDetectorStatus::Running;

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
        if self.word_detector_status == WordDetectorStatus::Running {
            self.word_detector_status = WordDetectorStatus::Ready;
        }
    }

    #[cfg(feature = "transcriber")]
    pub fn poll_detector_matches(&mut self) -> Vec<DaemonEvent> {
        // Drain all matches first to release the borrow on self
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
