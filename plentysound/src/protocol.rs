use async_trait::async_trait;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex as TokioMutex;

// TODO: improve protocol message structure. Only better JSON structure to call commands
#[derive(Serialize, Deserialize, Debug)]
pub enum ClientCommand {
    GetState,
    SelectSink(usize),
    SelectSong(usize),
    Play,
    SetVolume(f32),
    SetComfortNoise(f32),
    SetEqMidBoost(f32),
    AddSong(String),
    RemoveSong(usize),
    RefreshSinks,
    Quit,
    #[cfg(feature = "transcriber")]
    StartModelDownload,
    #[cfg(feature = "transcriber")]
    AddWordMapping {
        word: String,
        song_index: usize,
        source_description: String,
        output_description: String,
    },
    #[cfg(feature = "transcriber")]
    RemoveWordMapping(usize),
    #[cfg(feature = "transcriber")]
    StartWordDetector(u32),
    #[cfg(feature = "transcriber")]
    StopWordDetector,
    #[cfg(feature = "transcriber")]
    ModelDownloadComplete,
    #[cfg(feature = "transcriber")]
    ModelDownloadFailed(String),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SinkInfo {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub kind: String, // "Output" or "Input"
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SongInfo {
    pub path: String,
    pub name: String,
}

#[cfg(feature = "transcriber")]
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub enum WordDetectorStatus {
    #[default]
    Unavailable,
    Downloading,
    DownloadFailed(String),
    Ready,
    Running,
}

#[cfg(feature = "transcriber")]
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WordMapping {
    pub word: String,
    pub song_name: String,
    pub song_path: String,
    #[serde(default)]
    pub source_description: String,
    #[serde(default)]
    pub output_description: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct DaemonState {
    pub sinks: Vec<SinkInfo>,
    pub songs: Vec<SongInfo>,
    pub selected_sink: usize,
    pub selected_song: usize,
    pub volume: f32,
    pub comfort_noise: f32,
    pub eq_mid_boost: f32,
    pub now_playing: Option<String>,
    #[cfg(feature = "transcriber")]
    #[serde(default)]
    pub word_detector_status: WordDetectorStatus,
    #[cfg(feature = "transcriber")]
    #[serde(default)]
    pub word_mappings: Vec<WordMapping>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum DaemonEvent {
    State(DaemonState),
    SinksUpdated(Vec<SinkInfo>),
    PlaybackFinished,
    NowPlaying(Option<String>),
    Shutdown,
    #[cfg(feature = "transcriber")]
    WordDetected(String),
}

/// Limit protocol message size to 16MB
const MAX_PROTOCOL_MESSAGE_SIZE: usize = 16 * 1024 * 1024;

#[cfg(feature = "transcriber")]
pub const MODEL_REPO: &str = "yuri-potatoq/plentysound-vosk-models";
#[cfg(feature = "transcriber")]
pub const MODEL_ASSET_NAME: &str = "vosk-model-small-pt-0.3.tar.zst";
#[cfg(feature = "transcriber")]
pub const MODEL_SUBDIR: &str = "vosk-model-small-pt-0.3";

#[cfg(feature = "transcriber")]
pub fn default_model_dir() -> PathBuf {
    let data_dir = std::env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
            PathBuf::from(home).join(".local/share")
        });
    data_dir.join("plentysound").join("models")
}

#[cfg(feature = "transcriber")]
pub fn model_path() -> PathBuf {
    default_model_dir().join(MODEL_SUBDIR)
}

pub fn socket_path() -> PathBuf {
    let runtime_dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(runtime_dir).join("plentysound.sock")
}

#[derive(Debug, Clone)]
pub enum PlentyAPIError {
    UnknowError,
    FailToReceiveMessage(String),
    FailToSendMessage(String),
}

impl std::fmt::Display for PlentyAPIError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknowError => write!(f, "PlentyAPIError::UnknowError"),
            Self::FailToReceiveMessage(s) => {
                write!(f, "PlentyAPIError::FailToReceiveMessage: {}", s)
            }
            Self::FailToSendMessage(s) => write!(f, "PlentyAPIError::FailToSendMessage: {}", s),
        }
    }
}

impl std::error::Error for PlentyAPIError {
    fn description(&self) -> &str {
        match self {
            Self::UnknowError => "PlentyAPIError::UnknowError",
            Self::FailToReceiveMessage(_) => "PlentyAPIError::FailToReceiveMessage:",
            Self::FailToSendMessage(_) => "PlentyAPIError::FailToSendMessage",
        }
    }
}

pub type PlentyAPIResult<T> = anyhow::Result<T, anyhow::Error>;

/// Manages async stream I/O
/// Provides thread-safe async access to the socket
pub struct AsyncStreamManager<S>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
{
    read_half: TokioMutex<tokio::io::ReadHalf<S>>,
    write_half: TokioMutex<tokio::io::WriteHalf<S>>,
}

impl<S> AsyncStreamManager<S>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
{
    pub fn new(stream: S) -> Self {
        let (read_half, write_half) = tokio::io::split(stream);
        Self {
            read_half: TokioMutex::new(read_half),
            write_half: TokioMutex::new(write_half),
        }
    }

    /// Async read exact - waits for data or connection close
    async fn read_exact(&self, buf: &mut [u8]) -> std::io::Result<()> {
        use tokio::io::AsyncReadExt as _;
        let mut read_half = self.read_half.lock().await;
        read_half.read_exact(buf).await?;
        Ok(())
    }

    /// Async write all - non-blocking write with await
    async fn write_all(&self, buf: &[u8]) -> std::io::Result<()> {
        use tokio::io::AsyncWriteExt as _;
        let mut write_half = self.write_half.lock().await;
        write_half.write_all(buf).await
    }

    /// Async flush - ensures data is sent
    async fn flush(&self) -> std::io::Result<()> {
        use tokio::io::AsyncWriteExt as _;
        let mut write_half = self.write_half.lock().await;
        write_half.flush().await
    }

    /// Send a message asynchronously
    pub async fn send_message<T: Serialize>(&self, msg: T) -> std::io::Result<()> {
        let json = serde_json::to_vec(&msg)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        let len = (json.len() as u32).to_le_bytes();

        self.write_all(&len).await?;
        self.write_all(&json).await?;
        self.flush().await
    }

    /// Receive a message asynchronously
    pub async fn recv_message<T: DeserializeOwned>(&self) -> std::io::Result<Option<T>> {
        let mut len_buf = [0u8; 4];

        // Await until data arrives or connection closes
        self.read_exact(&mut len_buf).await?;
        let len = u32::from_le_bytes(len_buf) as usize;

        if len > MAX_PROTOCOL_MESSAGE_SIZE {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "message too large",
            ));
        }

        let mut buf = vec![0u8; len];
        self.read_exact(&mut buf).await?;

        serde_json::from_slice(&buf)
            .map(Some)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
}

/// Trait defining the protocol API contract
#[async_trait]
pub trait PlentyAPI: Send + Sync {
    async fn get_state(&self) -> PlentyAPIResult<Option<DaemonState>>;
    async fn send_state(&self, state: DaemonState) -> PlentyAPIResult<()>;
    async fn get_daemon_event(&self) -> PlentyAPIResult<Option<DaemonEvent>>;
    async fn send_daemon_event(&self, event: DaemonEvent) -> PlentyAPIResult<()>;
    async fn get_client_command(&self) -> PlentyAPIResult<Option<ClientCommand>>;
    async fn select_sink(&self, sink_id: usize) -> PlentyAPIResult<()>;
    async fn select_song(&self, song_id: usize) -> PlentyAPIResult<()>;
    async fn play(&self) -> PlentyAPIResult<()>;
    async fn set_volume(&self, value: f32) -> PlentyAPIResult<()>;
    async fn set_comfort_noise(&self, value: f32) -> PlentyAPIResult<()>;
    async fn set_eq_mid_boost(&self, value: f32) -> PlentyAPIResult<()>;
    async fn add_song(&self, song_path: String) -> PlentyAPIResult<()>;
    async fn remove_song(&self, song_id: usize) -> PlentyAPIResult<()>;
    async fn refresh_sinks(&self) -> PlentyAPIResult<()>;
    async fn quit(&self) -> PlentyAPIResult<()>;

    #[cfg(feature = "transcriber")]
    async fn start_model_download(&self) -> PlentyAPIResult<()>;
    #[cfg(feature = "transcriber")]
    async fn add_word_mapping(
        &self,
        word: String,
        song_index: usize,
        source_description: String,
        output_description: String,
    ) -> PlentyAPIResult<()>;
    #[cfg(feature = "transcriber")]
    async fn remove_word_mapping(&self, mapping_id: usize) -> PlentyAPIResult<()>;
    #[cfg(feature = "transcriber")]
    async fn start_word_detector(&self, node_id: u32) -> PlentyAPIResult<()>;
    #[cfg(feature = "transcriber")]
    async fn stop_word_detector(&self) -> PlentyAPIResult<()>;
}

/// Unified async API implementation for PlentySound protocol
pub struct PlentyAPIImpl<S>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
{
    stream_manager: Arc<AsyncStreamManager<S>>,
}

impl<S> PlentyAPIImpl<S>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
{
    pub fn new(stream: S) -> Self {
        Self::from_manager(Arc::new(AsyncStreamManager::new(stream)))
    }

    pub fn from_manager(stream_manager: Arc<AsyncStreamManager<S>>) -> Self {
        Self { stream_manager }
    }

    async fn send_message<T: serde::Serialize>(&self, msg: T) -> PlentyAPIResult<()> {
        self.stream_manager.send_message(msg).await.map_err(|e| {
            anyhow::Error::new(PlentyAPIError::FailToSendMessage(format!(
                "send_message: {:?}",
                e
            )))
        })
    }

    async fn recv_message<T: serde::de::DeserializeOwned>(&self) -> PlentyAPIResult<Option<T>> {
        self.stream_manager.recv_message::<T>().await.map_err(|e| {
            anyhow::Error::new(PlentyAPIError::FailToReceiveMessage(format!(
                "recv_message: {:?}",
                e
            )))
        })
    }
}


#[async_trait]
impl<S> PlentyAPI for PlentyAPIImpl<S>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + Sync,
{
    async fn get_state(&self) -> PlentyAPIResult<Option<DaemonState>> {
        self.recv_message::<DaemonState>().await
    }

    async fn send_state(&self, state: DaemonState) -> PlentyAPIResult<()> {
        self.send_message(state).await
    }

    async fn get_daemon_event(&self) -> PlentyAPIResult<Option<DaemonEvent>> {
        self.recv_message::<DaemonEvent>().await
    }

    async fn send_daemon_event(&self, event: DaemonEvent) -> PlentyAPIResult<()> {
        self.send_message(event).await
    }

    async fn get_client_command(&self) -> PlentyAPIResult<Option<ClientCommand>> {
        self.recv_message::<ClientCommand>().await
    }

    async fn select_sink(&self, sink_id: usize) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::SelectSink(sink_id)).await
    }

    async fn select_song(&self, song_id: usize) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::SelectSong(song_id)).await
    }

    async fn play(&self) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::Play).await
    }

    async fn set_volume(&self, value: f32) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::SetVolume(value)).await
    }

    async fn set_comfort_noise(&self, value: f32) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::SetComfortNoise(value))
            .await
    }

    async fn set_eq_mid_boost(&self, value: f32) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::SetEqMidBoost(value)).await
    }

    async fn add_song(&self, song_path: String) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::AddSong(song_path)).await
    }

    async fn remove_song(&self, song_id: usize) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::RemoveSong(song_id)).await
    }

    async fn refresh_sinks(&self) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::RefreshSinks).await
    }

    async fn quit(&self) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::Quit).await
    }

    #[cfg(feature = "transcriber")]
    async fn start_model_download(&self) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::StartModelDownload).await
    }

    #[cfg(feature = "transcriber")]
    async fn add_word_mapping(
        &self,
        word: String,
        song_index: usize,
        source_description: String,
        output_description: String,
    ) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::AddWordMapping {
            word,
            song_index,
            source_description,
            output_description,
        })
        .await
    }

    #[cfg(feature = "transcriber")]
    async fn remove_word_mapping(&self, mapping_id: usize) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::RemoveWordMapping(mapping_id))
            .await
    }

    #[cfg(feature = "transcriber")]
    async fn start_word_detector(&self, node_id: u32) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::StartWordDetector(node_id))
            .await
    }

    #[cfg(feature = "transcriber")]
    async fn stop_word_detector(&self) -> PlentyAPIResult<()> {
        self.send_message(ClientCommand::StopWordDetector).await
    }
}
