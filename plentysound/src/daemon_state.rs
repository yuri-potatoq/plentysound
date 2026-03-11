use crate::pipewire::{DeviceKind, PwSink};
use crate::protocol::{ClientCommand, DaemonEvent, SinkInfo, SongInfo};
use std::path::PathBuf;

#[cfg(feature = "transcriber")]
use crate::protocol::{WordDetectorStatus, WordMapping};

#[derive(Debug, Clone)]
pub struct Song {
    pub path: PathBuf,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SideEffect {
    SaveConfig,
    RefreshSinks,
    PlaySong,
    StopPlayback(u64),
    #[cfg(feature = "transcriber")]
    StartDetector(u32),
    #[cfg(feature = "transcriber")]
    StopDetector,
}

pub struct DaemonCoreState {
    pub sinks: Vec<PwSink>,
    pub selected_sink: usize,
    pub songs: Vec<Song>,
    pub selected_song: usize,
    pub volume: f32,
    pub comfort_noise: f32,
    pub eq_mid_boost: f32,
    pub now_playing: Option<String>,
    #[cfg(feature = "transcriber")]
    pub word_mappings: Vec<WordMapping>,
    #[cfg(feature = "transcriber")]
    pub word_detector_status: WordDetectorStatus,
}

impl DaemonCoreState {
    pub fn new(
        songs: Vec<Song>,
        volume: f32,
        comfort_noise: f32,
        eq_mid_boost: f32,
    ) -> Self {
        DaemonCoreState {
            sinks: Vec::new(),
            selected_sink: 0,
            songs,
            selected_song: 0,
            volume,
            comfort_noise,
            eq_mid_boost,
            now_playing: None,
            #[cfg(feature = "transcriber")]
            word_mappings: Vec::new(),
            #[cfg(feature = "transcriber")]
            word_detector_status: WordDetectorStatus::Unavailable,
        }
    }

    /// Modify DaemonCoreState with new state given the ClientCommand received.
    /// We must return two lists wrapped for a tuple:
    /// 
    /// - Fist list aggregates all events the daemon should perform to update the state 
    /// given the ClientCommand and them we broadcast back the delta of state updated.
    /// - Second list are return to tell daemon compensation events to keep application
    /// up to data given the state changes performed.
    pub fn apply_command(
        &mut self,
        cmd: ClientCommand,
    ) -> (Vec<DaemonEvent>, Vec<SideEffect>) {
        match cmd {
            ClientCommand::GetState => {
                // Snapshot assembly stays on DaemonApp (needs active_playbacks)
                (vec![], vec![])
            }
            ClientCommand::SelectSink(idx) => {
                if idx < self.sinks.len() {
                    self.selected_sink = idx;
                }
                (vec![DaemonEvent::SinkSelected(self.selected_sink)], vec![])
            }
            ClientCommand::SelectSong(idx) => {
                if idx < self.songs.len() {
                    self.selected_song = idx;
                }
                (vec![DaemonEvent::SongSelected(self.selected_song)], vec![])
            }
            ClientCommand::Play => {
                // now_playing is set by DaemonApp::play_selected_song after toggle check
                (vec![], vec![SideEffect::PlaySong])
            }
            ClientCommand::SetVolume(v) => {
                self.volume = v.clamp(0.0, 5.0);
                (
                    vec![DaemonEvent::VolumeChanged(self.volume)],
                    vec![SideEffect::SaveConfig],
                )
            }
            ClientCommand::SetComfortNoise(v) => {
                self.comfort_noise = v.clamp(0.0, 0.05);
                (
                    vec![DaemonEvent::ComfortNoiseChanged(self.comfort_noise)],
                    vec![SideEffect::SaveConfig],
                )
            }
            ClientCommand::SetEqMidBoost(v) => {
                self.eq_mid_boost = v.clamp(0.0, 3.0);
                (
                    vec![DaemonEvent::EqMidBoostChanged(self.eq_mid_boost)],
                    vec![SideEffect::SaveConfig],
                )
            }
            ClientCommand::AddSong(path_str) => {
                let path = PathBuf::from(&path_str);
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string());
                self.songs.push(Song {
                    path: path.clone(),
                    name: name.clone(),
                });
                (
                    vec![DaemonEvent::SongAdded(SongInfo {
                        path: path.display().to_string(),
                        name,
                    })],
                    vec![SideEffect::SaveConfig],
                )
            }
            ClientCommand::RemoveSong(idx) => {
                if idx < self.songs.len() {
                    self.songs.remove(idx);
                    if self.selected_song >= self.songs.len() && !self.songs.is_empty() {
                        self.selected_song = self.songs.len() - 1;
                    }
                    (
                        vec![DaemonEvent::SongRemoved {
                            index: idx,
                            new_selected: self.selected_song,
                        }],
                        vec![SideEffect::SaveConfig],
                    )
                } else {
                    (vec![], vec![])
                }
            }
            ClientCommand::StopPlayback(id) => {
                (vec![], vec![SideEffect::StopPlayback(id)])
            }
            ClientCommand::RefreshSinks => {
                (vec![], vec![SideEffect::RefreshSinks])
            }
            ClientCommand::Quit => {
                (vec![DaemonEvent::Shutdown], vec![])
            }
            #[cfg(feature = "transcriber")]
            ClientCommand::StartModelDownload => {
                self.word_detector_status = WordDetectorStatus::Downloading;
                (
                    vec![DaemonEvent::WordDetectorStatusChanged(
                        self.word_detector_status.clone(),
                    )],
                    vec![],
                )
            }
            #[cfg(feature = "transcriber")]
            ClientCommand::AddWordMapping {
                word,
                song_index,
                source_description,
                output_description,
            } => {
                if song_index < self.songs.len() {
                    let song = &self.songs[song_index];
                    let mapping = WordMapping {
                        word,
                        song_name: song.name.clone(),
                        song_path: song.path.display().to_string(),
                        source_description,
                        output_description,
                    };
                    self.word_mappings.push(mapping.clone());
                    (
                        vec![DaemonEvent::WordMappingAdded(mapping)],
                        vec![SideEffect::SaveConfig],
                    )
                } else {
                    (vec![], vec![])
                }
            }
            #[cfg(feature = "transcriber")]
            ClientCommand::RemoveWordMapping(idx) => {
                if idx < self.word_mappings.len() {
                    self.word_mappings.remove(idx);
                    (
                        vec![DaemonEvent::WordMappingRemoved(idx)],
                        vec![SideEffect::SaveConfig],
                    )
                } else {
                    (vec![], vec![])
                }
            }
            #[cfg(feature = "transcriber")]
            ClientCommand::StartWordDetector(node_id) => {
                (vec![], vec![SideEffect::StartDetector(node_id)])
            }
            #[cfg(feature = "transcriber")]
            ClientCommand::StopWordDetector => {
                (vec![], vec![SideEffect::StopDetector])
            }
            #[cfg(feature = "transcriber")]
            ClientCommand::ModelDownloadComplete => {
                self.word_detector_status = WordDetectorStatus::Ready;
                (
                    vec![DaemonEvent::WordDetectorStatusChanged(
                        WordDetectorStatus::Ready,
                    )],
                    vec![],
                )
            }
            #[cfg(feature = "transcriber")]
            ClientCommand::ModelDownloadFailed(msg) => {
                self.word_detector_status =
                    WordDetectorStatus::DownloadFailed(msg.clone());
                (
                    vec![DaemonEvent::WordDetectorStatusChanged(
                        WordDetectorStatus::DownloadFailed(msg),
                    )],
                    vec![],
                )
            }
        }
    }

    pub fn apply_sinks_update(&mut self, new_sinks: Vec<PwSink>) -> Vec<DaemonEvent> {
        self.sinks = new_sinks;
        if self.selected_sink >= self.sinks.len() && !self.sinks.is_empty() {
            self.selected_sink = self.sinks.len() - 1;
        }
        vec![DaemonEvent::SinksUpdated(self.sinks_to_info())]
    }

    pub fn apply_playback_finished(&mut self) -> Vec<DaemonEvent> {
        self.now_playing = None;
        vec![
            DaemonEvent::PlaybackFinished,
            DaemonEvent::NowPlaying(None),
        ]
    }

    pub fn sinks_to_info(&self) -> Vec<SinkInfo> {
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

    pub fn songs_to_info(&self) -> Vec<SongInfo> {
        self.songs
            .iter()
            .map(|s| SongInfo {
                path: s.path.display().to_string(),
                name: s.name.clone(),
            })
            .collect()
    }
}
