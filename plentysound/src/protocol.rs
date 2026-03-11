use async_trait::async_trait;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex as TokioMutex;

// TODO: improve protocol message structure. Only better JSON structure to call commands
#[derive(Serialize, Deserialize, Debug, PartialEq)]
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
    StopPlayback(u64),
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

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlaybackInfo {
    pub song_path: String,
    pub song_name: String,
    pub duration_seconds: f32,
    pub elapsed_seconds: f32,
    pub playback_id: u64,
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
    #[serde(default)]
    pub active_playbacks: Vec<PlaybackInfo>,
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
    SinkSelected(usize),
    SongSelected(usize),
    VolumeChanged(f32),
    ComfortNoiseChanged(f32),
    EqMidBoostChanged(f32),
    SongAdded(SongInfo),
    SongRemoved { index: usize, new_selected: usize },
    PlaybackFinished,
    NowPlaying(Option<String>),
    Shutdown,
    PlaybackStarted(PlaybackInfo),
    PlaybackProgress(u64, f32), // (playback_id, elapsed_seconds)
    PlaybackStopped(u64),       // playback_id
    #[cfg(feature = "transcriber")]
    WordDetected(String),
    #[cfg(feature = "transcriber")]
    WordDetectorStatusChanged(WordDetectorStatus),
    #[cfg(feature = "transcriber")]
    WordMappingAdded(WordMapping),
    #[cfg(feature = "transcriber")]
    WordMappingRemoved(usize),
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
    async fn stop_playback(&self, playback_id: u64) -> PlentyAPIResult<()>;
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


/// Macro to implement PlentyAPI trait methods without #[async_trait].
/// 
/// Generates Pin<Box<Future>> form directly, matching async_trait's expansion
/// 
/// #### Usage
/// ```
/// use plentysound::{impl_trait_methods, protocol::*};
/// use async_trait::async_trait;
/// 
/// struct SomeAPIImpl {}
/// 
/// impl SomeAPIImpl {
///     async fn send_message<T: serde::Serialize>(&self, msg: T) -> PlentyAPIResult<()> {
///         todo!("send_message")         
///     }
/// 
///     async fn recv_message<T: serde::de::DeserializeOwned>(&self) -> PlentyAPIResult<Option<T>> {
///         todo!("recv_message")
///     }
/// }
/// 
/// impl PlentyAPI for SomeAPIImpl {
///     // All the methods will be implemented as async functions
///     impl_trait_methods! {
///         // Receiver pattern: 
///         // `function_name -> EventResponseType;`
///         // Implement receiver boiler-plate for `function_name` identifier
///         // which will return a `PlentyAPIResult<EventResponseType>` without block
///         get_state -> DaemonState;       
///         get_daemon_event -> DaemonEvent;
///         get_client_command -> ClientCommand;
///
///         // Sender pattern: 
///         // `function_name(arg: EventDataType);`
///         // Implement sender boiler-plate for `function_name` identifier
///         // which will send event of type `EventDataType`, which was given as argument,
///         // without block and with no return expect a `PlentyAPIResult<()>`
///         send_state(state: DaemonState);
///         send_daemon_event(event: DaemonEvent);
///         
///         // Sender pattern: 
///         // `function_name :: EventDataType;`
///         // Implement sender boiler-plate for `function_name` identifier
///         // which will send event of type `EventDataType`, which don't need data arguments,
///         // without block and with no return expect a `PlentyAPIResult<()>`
///         play :: Play;
///         refresh_sinks :: RefreshSinks;
///         quit :: Quit;
/// 
///         // Sender pattern: 
///         // `function_name(event_arguments: usize) :: RequestEventType;`
///         // Implement sender boiler-plate for `function_name` identifier
///         // which will send request event of type `RequestEventType`.
///         // We use arguments to construct the event `RequestEventType`
///         select_sink(sink_id: usize) :: SelectSink;
///         select_song(song_id: usize) :: SelectSong;
///         set_volume(value: f32) :: SetVolume;
///         set_comfort_noise(value: f32) :: SetComfortNoise;
///         set_eq_mid_boost(value: f32) :: SetEqMidBoost;
///         add_song(song_path: String) :: AddSong;
///         remove_song(song_id: usize) :: RemoveSong;
///         stop_playback(playback_id: u64) :: StopPlayback;
///     }
/// }
/// ```
#[macro_export]
macro_rules! impl_trait_methods {
    () => {};

    // RECEIVER: get_state -> DaemonState;
    ($fn_name:ident -> $response_type:ty; $($rest:tt)*) => {
        fn $fn_name<'life0, 'async_trait>(
            &'life0 self,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = PlentyAPIResult<Option<$response_type>>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async move {
                self.recv_message::<$response_type>().await
            })
        }
        impl_trait_methods!($($rest)*);
    };

    // SENDER no params: play :: Play;
    ($fn_name:ident :: $command_variant:ident; $($rest:tt)*) => {
        fn $fn_name<'life0, 'async_trait>(
            &'life0 self,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = PlentyAPIResult<()>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async move {
                self.send_message(ClientCommand::$command_variant).await
            })
        }
        impl_trait_methods!($($rest)*);
    };

    // SENDER direct: send_state(state: DaemonState);
    ($fn_name:ident($param:ident: $param_type:ty); $($rest:tt)*) => {
        fn $fn_name<'life0, 'async_trait>(
            &'life0 self,
            $param: $param_type,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = PlentyAPIResult<()>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async move {
                self.send_message($param).await
            })
        }
        impl_trait_methods!($($rest)*);
    };

    // SENDER with params: select_sink(sink_id: usize) :: SelectSink;
    ($fn_name:ident($($param:ident: $param_type:ty),+) :: $command_variant:ident; $($rest:tt)*) => {
        fn $fn_name<'life0, 'async_trait>(
            &'life0 self,
            $($param: $param_type),+
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = PlentyAPIResult<()>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async move {
                self.send_message(ClientCommand::$command_variant($($param),+)).await
            })
        }
        impl_trait_methods!($($rest)*);
    };

    // SENDER struct params: add_word_mapping { word, song_index, source_description, output_description } -> AddWordMapping;
    ($fn_name:ident { $($field:ident: $field_type:ty),+ } -> $command_variant:ident; $($rest:tt)*) => {
        fn $fn_name<'life0, 'async_trait>(
            &'life0 self,
            $($field: $field_type),+
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = PlentyAPIResult<()>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async move {
                self.send_message(ClientCommand::$command_variant { $($field),+ }).await
            })
        }
        impl_trait_methods!($($rest)*);
    };
}


// No #[async_trait] here — the macro generates the Pin<Box<Future>> form directly
impl<S> PlentyAPI for PlentyAPIImpl<S>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + Sync,
{
    impl_trait_methods! {
        get_state -> DaemonState;
        get_daemon_event -> DaemonEvent;
        get_client_command -> ClientCommand;
        send_state(state: DaemonState);
        send_daemon_event(event: DaemonEvent);
        play :: Play;
        refresh_sinks :: RefreshSinks;
        quit :: Quit;
        select_sink(sink_id: usize) :: SelectSink;
        select_song(song_id: usize) :: SelectSong;
        set_volume(value: f32) :: SetVolume;
        set_comfort_noise(value: f32) :: SetComfortNoise;
        set_eq_mid_boost(value: f32) :: SetEqMidBoost;
        add_song(song_path: String) :: AddSong;
        remove_song(song_id: usize) :: RemoveSong;
        stop_playback(playback_id: u64) :: StopPlayback;
    }

    #[cfg(feature = "transcriber")]
    impl_trait_methods! {
        start_model_download :: StartModelDownload;
        add_word_mapping { word: String, song_index: usize, source_description: String, output_description: String } -> AddWordMapping;
        remove_word_mapping(mapping_id: usize) :: RemoveWordMapping;
        start_word_detector(node_id: u32) :: StartWordDetector;
        stop_word_detector :: StopWordDetector;
    }
}
