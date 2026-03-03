use anyhow::Context;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::ffi::os_str::Display;
use std::io::{sink, Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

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

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SinkInfo {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub kind: String, // "Output" or "Input"
}

#[derive(Serialize, Deserialize, Clone, Debug)]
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
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct WordMapping {
    pub word: String,
    pub song_name: String,
    pub song_path: String,
    #[serde(default)]
    pub source_description: String,
    #[serde(default)]
    pub output_description: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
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

#[derive(Serialize, Deserialize, Debug, Clone)]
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
            Self::FailToReceiveMessage(s) => "PlentyAPIError::FailToReceiveMessage:",
            Self::FailToSendMessage(s) => "PlentyAPIError::FailToSendMessage",
        }
    }
}

pub type PlentyAPIResult<T> = anyhow::Result<T, anyhow::Error>;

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

pub struct PlentyGlobalAPI<S: Write + Read> {
    stream: Mutex<S>,
    blocking_mode: bool,
}

impl<S: Write + Read> PlentyGlobalAPI<S> {
    /// Create API in blocking mode - for daemon reader threads
    pub fn new_blocking(stream: S) -> Self {
        Self {
            stream: Mutex::new(stream),
            blocking_mode: true,
        }
    }

    /// Create API in non-blocking mode - for client polling
    pub fn new_nonblocking(stream: S) -> Self {
        Self {
            stream: Mutex::new(stream),
            blocking_mode: false,
        }
    }

    /// Default constructor (non-blocking for backward compatibility)
    pub fn new(stream: S) -> Self {
        Self::new_nonblocking(stream)
    }

    fn send_message<T: Serialize>(&self, msg: T) -> std::io::Result<()> {
        let json = serde_json::to_vec(&msg)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        let len = (json.len() as u32).to_le_bytes();

        let mut stream = self.stream.lock().map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::Other, format!("Mutex poisoned: {}", e))
        })?;

        stream.write_all(&len)?;
        stream.write_all(&json)?;
        stream.flush()
    }

    fn recv_message<T: DeserializeOwned>(&self) -> std::io::Result<Option<T>> {
        if self.blocking_mode {
            self.recv_message_blocking().map(Some)
        } else {
            self.recv_message_nonblocking()
        }
    }

    fn recv_message_blocking<T: DeserializeOwned>(&self) -> std::io::Result<T> {
        let mut len_buf = [0u8; 4];
        let mut stream = self.stream.lock().map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::Other, format!("Mutex poisoned: {}", e))
        })?;

        // Block until data arrives or connection closes
        stream.read_exact(&mut len_buf)?;
        let len = u32::from_le_bytes(len_buf) as usize;

        if len > MAX_PROTOCOL_MESSAGE_SIZE {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "message too large",
            ));
        }

        let mut buf = vec![0u8; len];
        stream.read_exact(&mut buf)?;

        serde_json::from_slice(&buf)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    fn recv_message_nonblocking<T: DeserializeOwned>(&self) -> std::io::Result<Option<T>> {
        let mut len_buf = [0u8; 4];
        let mut stream = self.stream.lock().map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::Other, format!("Mutex poisoned: {}", e))
        })?;

        // Try to read length, return None if would block
        match stream.read_exact(&mut len_buf) {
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

        // Try to read payload, return None if would block
        match stream.read_exact(&mut buf) {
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

impl<S: Write + Read> PlentyAPI for PlentyGlobalAPI<S> {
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
        // Transcriber commands - no params
        start_model_download :: StartModelDownload;
        stop_word_detector :: StopWordDetector;

        // Transcriber commands - tuple params
        start_word_detector(node_id: u32) :: StartWordDetector;
        remove_word_mapping(mapping_id: usize) :: RemoveWordMapping;

        // Transcriber commands - struct params
        add_word_mapping {
            word: String,
            song_index: usize,
            source_description: String,
            output_description: String
        } -> AddWordMapping;
    }
}

// fn connect_to_daemon() -> Result<UnixStream> {
//     let path = socket_path();
//     UnixStream::connect(&path)
//         .with_context(|| format!("Cannot connect to daemon at {}", path.display()))
// }

// pub fn run_or_start() -> Result<()> {
//     // Try connecting to existing daemon
//     let stream = match connect_to_daemon() {
//         Ok(s) => s,
//         Err(_) => {
//             // No daemon running, spawn one
//             spawn_daemon()?;
//             // Wait for socket to appear
//             let path = socket_path();
//             let mut connected = None;
//             for _ in 0..50 {
//                 std::thread::sleep(Duration::from_millis(100));
//                 if let Ok(s) = UnixStream::connect(&path) {
//                     connected = Some(s);
//                     break;
//                 }
//             }
//             connected.context("Daemon did not start in time")?
//         }
//     };

//     let mut app = ClientApp::new(stream)?;
//     run_tui(&mut app)
// }

pub fn send_message<T: Serialize>(stream: &mut impl Write, msg: &T) -> std::io::Result<()> {
    let json =
        serde_json::to_vec(msg).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    let len = (json.len() as u32).to_le_bytes();
    stream.write_all(&len)?;
    stream.write_all(&json)?;
    stream.flush()
}

pub fn recv_message<T: DeserializeOwned>(stream: &mut impl Read) -> std::io::Result<T> {
    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf)?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > 16 * 1024 * 1024 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "message too large",
        ));
    }
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf)?;
    serde_json::from_slice(&buf)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}
