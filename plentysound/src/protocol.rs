use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Trait for streams that support blocking mode control and I/O operations
/// Implemented by UnixStream and mock streams for testing
pub trait Blockable: Read + Write {
    /// Set the blocking mode of the stream
    /// blocking=true: read operations block until data is available
    /// blocking=false: read operations return WouldBlock if no data
    fn set_blocking_mode(&mut self, blocking: bool) -> std::io::Result<()>;
}

#[cfg(unix)]
impl Blockable for std::os::unix::net::UnixStream {
    fn set_blocking_mode(&mut self, blocking: bool) -> std::io::Result<()> {
        self.set_nonblocking(!blocking)
    }
}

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

/// Manages stream I/O and blocking mode control
/// Provides a testable abstraction over Unix sockets or any Blockable stream
pub struct StreamManager<S: Blockable> {
    stream: Mutex<S>,
}

impl<S: Blockable> StreamManager<S> {
    pub fn new(stream: S) -> Self {
        Self {
            stream: Mutex::new(stream),
        }
    }

    /// Set blocking mode on the underlying stream
    pub fn set_blocking(&self, blocking: bool) -> std::io::Result<()> {
        let mut stream = self.stream.lock().map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::Other, format!("Mutex poisoned: {}", e))
        })?;
        stream.set_blocking_mode(blocking)
    }

    /// Thread-safe read exact - delegates to underlying stream
    pub fn read_exact(&self, buf: &mut [u8]) -> std::io::Result<()> {
        let mut stream = self.stream.lock().map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::Other, format!("Mutex poisoned: {}", e))
        })?;
        stream.read_exact(buf)
    }

    /// Thread-safe write all - delegates to underlying stream
    pub fn write_all(&self, buf: &[u8]) -> std::io::Result<()> {
        let mut stream = self.stream.lock().map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::Other, format!("Mutex poisoned: {}", e))
        })?;
        stream.write_all(buf)
    }

    /// Thread-safe flush - delegates to underlying stream
    pub fn flush(&self) -> std::io::Result<()> {
        let mut stream = self.stream.lock().map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::Other, format!("Mutex poisoned: {}", e))
        })?;
        stream.flush()
    }
}

pub trait PlentyAPI {
    // type Result<T> = PlentyAPIResult<T>;
    // change to unstable support trait associated types

    fn get_state(&self) -> PlentyAPIResult<Option<DaemonState>>;

    fn send_state(&self, state: DaemonState) -> PlentyAPIResult<()>;

    fn get_daemon_event(&self) -> PlentyAPIResult<Option<DaemonEvent>>;

    fn send_daemon_event(&self, event: DaemonEvent) -> PlentyAPIResult<()>;

    fn get_client_command(&self) -> PlentyAPIResult<Option<ClientCommand>>;

    fn select_sink(&self, sink_id: usize) -> PlentyAPIResult<()>;

    fn select_song(&self, song_id: usize) -> PlentyAPIResult<()>;

    fn play(&self) -> PlentyAPIResult<()>;

    fn set_volume(&self, value: f32) -> PlentyAPIResult<()>;

    fn set_comfort_noise(&self, value: f32) -> PlentyAPIResult<()>;

    fn set_eq_mid_boost(&self, value: f32) -> PlentyAPIResult<()>;

    fn add_song(&self, song_path: String) -> PlentyAPIResult<()>;

    fn remove_song(&self, song_id: usize) -> PlentyAPIResult<()>;

    fn refresh_sinks(&self) -> PlentyAPIResult<()>;

    fn quit(&self) -> PlentyAPIResult<()>;

    #[cfg(feature = "transcriber")]
    fn start_model_download(&self) -> PlentyAPIResult<()>;

    #[cfg(feature = "transcriber")]
    fn add_word_mapping(
        &self,
        word: String,
        song_index: usize,
        source_description: String,
        output_description: String,
    ) -> PlentyAPIResult<()>;

    #[cfg(feature = "transcriber")]
    fn remove_word_mapping(&self, mapping_id: usize) -> PlentyAPIResult<()>;

    #[cfg(feature = "transcriber")]
    fn start_word_detector(&self, node_id: u32) -> PlentyAPIResult<()>;

    #[cfg(feature = "transcriber")]
    fn stop_word_detector(&self) -> PlentyAPIResult<()>;
}

pub struct PlentyGlobalAPI<S: Blockable> {
    stream_manager: Arc<StreamManager<S>>,
}

impl<S: Blockable> PlentyGlobalAPI<S> {
    pub fn new(stream: S) -> Self {
        Self {
            stream_manager: Arc::new(StreamManager::new(stream)),
        }
    }

    /// Get blocking API - automatically sets stream to blocking mode
    /// Returns a new wrapper each time, allowing fluent API: api.blocking().send()
    pub fn blocking(&self) -> BlockingAPI<S> {
        // Set blocking mode on the underlying stream
        self.stream_manager.set_blocking(true).ok();
        BlockingAPI {
            stream_manager: self.stream_manager.clone(),
        }
    }

    /// Get non-blocking API - automatically sets stream to non-blocking mode
    /// Returns a new wrapper each time, allowing fluent API: api.nonblocking().recv()
    pub fn nonblocking(&self) -> NonBlockingAPI<S> {
        // Set non-blocking mode on the underlying stream
        self.stream_manager.set_blocking(false).ok();
        NonBlockingAPI {
            stream_manager: self.stream_manager.clone(),
        }
    }
}

/// Blocking API wrapper - recv methods block until data available
pub struct BlockingAPI<S: Blockable> {
    stream_manager: Arc<StreamManager<S>>,
}

impl<S: Blockable> BlockingAPI<S> {
    fn send_message<T: Serialize>(&self, msg: T) -> std::io::Result<()> {
        let json = serde_json::to_vec(&msg)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        let len = (json.len() as u32).to_le_bytes();

        self.stream_manager.write_all(&len)?;
        self.stream_manager.write_all(&json)?;
        self.stream_manager.flush()
    }

    fn recv_message<T: DeserializeOwned>(&self) -> std::io::Result<Option<T>> {
        let mut len_buf = [0u8; 4];

        // Block until data arrives or connection closes
        self.stream_manager.read_exact(&mut len_buf)?;
        let len = u32::from_le_bytes(len_buf) as usize;

        if len > MAX_PROTOCOL_MESSAGE_SIZE {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "message too large",
            ));
        }

        let mut buf = vec![0u8; len];
        self.stream_manager.read_exact(&mut buf)?;

        serde_json::from_slice(&buf)
            .map(Some)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
}

/// Non-blocking API wrapper - recv methods return None if no data
pub struct NonBlockingAPI<S: Blockable> {
    stream_manager: Arc<StreamManager<S>>,
}

impl<S: Blockable> NonBlockingAPI<S> {
    fn send_message<T: Serialize>(&self, msg: T) -> std::io::Result<()> {
        let json = serde_json::to_vec(&msg)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        let len = (json.len() as u32).to_le_bytes();

        self.stream_manager.write_all(&len)?;
        self.stream_manager.write_all(&json)?;
        self.stream_manager.flush()
    }

    fn recv_message<T: DeserializeOwned>(&self) -> std::io::Result<Option<T>> {
        let mut len_buf = [0u8; 4];

        match self.stream_manager.read_exact(&mut len_buf) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(None),
            Err(e) => return Err(e),
        }

        let len = u32::from_le_bytes(len_buf) as usize;
        if len > MAX_PROTOCOL_MESSAGE_SIZE {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "message too large",
            ));
        }

        let mut buf = vec![0u8; len];

        match self.stream_manager.read_exact(&mut buf) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(None),
            Err(e) => return Err(e),
        }

        serde_json::from_slice(&buf)
            .map(Some)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
}

macro_rules! impl_api_methods {
    () => {};

    // SENDER: No params
    ($fn_name:ident :: $command_variant:ident; $($rest:tt)*) => {
        fn $fn_name(&self) -> PlentyAPIResult<()> {
            self.send_message(ClientCommand::$command_variant)
                .map_err(|e| anyhow::Error::new(PlentyAPIError::FailToSendMessage(
                    format!("{}: {:?}", stringify!($fn_name), e)
                )))
        }
        impl_api_methods!($($rest)*);
    };

    // SENDER: single type param: send_state(value: DaemonState);
    ($fn_name:ident($param:ident: $param_type:ty); $($rest:tt)*) => {
        fn $fn_name(&self, $param: $param_type) -> PlentyAPIResult<()> {
            self.send_message($param)
                .map_err(|e| anyhow::Error::new(PlentyAPIError::FailToSendMessage(
                    format!("{}: {:?}", stringify!($fn_name), e)
                )))
        }
        impl_api_methods!($($rest)*);
    };

    // SENDER: Tuple params: set_volume(value: f32) -> SetVolume;
    ($fn_name:ident($($param:ident: $param_type:ty),+) :: $command_variant:ident; $($rest:tt)*) => {
        fn $fn_name(&self, $($param: $param_type),+) -> PlentyAPIResult<()> {
            self.send_message(ClientCommand::$command_variant($($param),+))
                .map_err(|e| anyhow::Error::new(PlentyAPIError::FailToSendMessage(
                    format!("{}: {:?}", stringify!($fn_name), e)
                )))
        }
        impl_api_methods!($($rest)*);
    };

    // SENDER: Struct params: add_word_mapping { word: String, song_index: usize } -> AddWordMapping;
    ($fn_name:ident { $($field:ident: $field_type:ty),+ } -> $command_variant:ident; $($rest:tt)*) => {
        fn $fn_name(&self, $($field: $field_type),+) -> PlentyAPIResult<()> {
            self.send_message(ClientCommand::$command_variant { $($field),+ })
                .map_err(|e| anyhow::Error::new(PlentyAPIError::FailToSendMessage(
                    format!("{}: {:?}", stringify!($fn_name), e)
                )))
        }
        impl_api_methods!($($rest)*);
    };

    // RECEIVER
    ($fn_name:ident -> $response_type:ty; $($rest:tt)*) => {
        fn $fn_name(&self) -> PlentyAPIResult<Option<$response_type>> {
            self.recv_message::<$response_type>()
                .map_err(|e|
                    anyhow::Error::new(PlentyAPIError::FailToReceiveMessage(
                    format!("{}: {:?}", stringify!($fn_name), e)
                )))
        }
        impl_api_methods!($($rest)*);
    };
}

impl<S: Blockable> PlentyAPI for BlockingAPI<S> {
    impl_api_methods! {
        // receivers, always no params
        get_state -> DaemonState;
        get_daemon_event -> DaemonEvent;
        get_client_command -> ClientCommand;

        // sender, no params
        play :: Play;
        refresh_sinks :: RefreshSinks;
        quit :: Quit;

        // senders, tuple-style params
        send_state(state: DaemonState);
        send_daemon_event(event: DaemonEvent);
        select_sink(sink_id: usize) :: SelectSink;
        select_song(song_id: usize) :: SelectSong;
        set_volume(value: f32) :: SetVolume;
        set_comfort_noise(value: f32) :: SetComfortNoise;
        set_eq_mid_boost(value: f32) :: SetEqMidBoost;
        add_song(song_id: String) :: AddSong;
        remove_song(song_id: usize) :: RemoveSong;
    }

    #[cfg(feature = "transcriber")]
    impl_api_methods! {
        // transcriber commands - no params
        start_model_download :: StartModelDownload;
        stop_word_detector :: StopWordDetector;

        // transcriber commands - tuple params
        start_word_detector(node_id: u32) :: StartWordDetector;
        remove_word_mapping(mapping_id: usize) :: RemoveWordMapping;

        // transcriber commands - struct params
        add_word_mapping {
            word: String,
            song_index: usize,
            source_description: String,
            output_description: String
        } -> AddWordMapping;
    }
}

impl<S: Blockable> PlentyAPI for NonBlockingAPI<S> {
    impl_api_methods! {
        // receivers, always no params
        get_state -> DaemonState;
        get_daemon_event -> DaemonEvent;
        get_client_command -> ClientCommand;

        // sender, no params
        play :: Play;
        refresh_sinks :: RefreshSinks;
        quit :: Quit;

        // senders, tuple-style params
        send_state(state: DaemonState);
        send_daemon_event(event: DaemonEvent);
        select_sink(sink_id: usize) :: SelectSink;
        select_song(song_id: usize) :: SelectSong;
        set_volume(value: f32) :: SetVolume;
        set_comfort_noise(value: f32) :: SetComfortNoise;
        set_eq_mid_boost(value: f32) :: SetEqMidBoost;
        add_song(song_id: String) :: AddSong;
        remove_song(song_id: usize) :: RemoveSong;
    }

    #[cfg(feature = "transcriber")]
    impl_api_methods! {
        // transcriber commands - no params
        start_model_download :: StartModelDownload;
        stop_word_detector :: StopWordDetector;

        // transcriber commands - tuple params
        start_word_detector(node_id: u32) :: StartWordDetector;
        remove_word_mapping(mapping_id: usize) :: RemoveWordMapping;

        // transcriber commands - struct params
        add_word_mapping {
            word: String,
            song_index: usize,
            source_description: String,
            output_description: String
        } -> AddWordMapping;
    }
}

