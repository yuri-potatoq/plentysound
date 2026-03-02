use serde::{de::DeserializeOwned, Deserialize, Serialize};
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

pub type PlentyAPIResult<T> = anyhow::Result<T, PlentyAPIError>;

pub trait PlentyAPI {
    // type Result<T> = PlentyAPIResult<T>;
    // change to unstable support trait associated types

    fn get_state(&mut self) -> PlentyAPIResult<DaemonState>;

    fn get_daemon_event(&mut self) -> PlentyAPIResult<DaemonEvent>;

    fn get_client_command(&mut self) -> PlentyAPIResult<ClientCommand>;

    fn select_sink(&mut self, sink_id: usize) -> PlentyAPIResult<()>;

    fn select_song(&mut self, song_id: usize) -> PlentyAPIResult<()>;

    fn play(&mut self) -> PlentyAPIResult<()>;

    fn set_volume(&mut self, value: f32) -> PlentyAPIResult<()>;

    fn set_comfort_noise(&mut self, value: f32) -> PlentyAPIResult<()>;

    fn set_eq_mid_boost(&mut self, value: f32) -> PlentyAPIResult<()>;

    fn add_song(&mut self, song_path: String) -> PlentyAPIResult<()>;

    fn remove_song(&mut self, song_id: usize) -> PlentyAPIResult<()>;

    fn refresh_sinks(&mut self) -> PlentyAPIResult<()>;

    fn quit(&mut self) -> PlentyAPIResult<()>;

    // #[cfg(feature = "transcriber")]
    // StartModelDownload,
    // #[cfg(feature = "transcriber")]
    // AddWordMapping {
    //     word: String,
    //     song_index: usize,
    //     source_description: String,
    //     output_description: String,
    // },
    // #[cfg(feature = "transcriber")]
    // RemoveWordMapping(usize),
    // #[cfg(feature = "transcriber")]
    // StartWordDetector(u32),
    // #[cfg(feature = "transcriber")]
    // StopWordDetector,
    // #[cfg(feature = "transcriber")]
    // ModelDownloadComplete,
    // #[cfg(feature = "transcriber")]
    // ModelDownloadFailed(String),
}

pub struct PlentyGlobalAPI<S: Write + Read> {
    stream: Mutex<S>,
}

impl<S: Write + Read> PlentyGlobalAPI<S> {
    pub fn new(stream: S) -> Self {
        Self {
            stream: Mutex::new(stream),
        }
    }

    fn send_message<T: Serialize>(&mut self, msg: T) -> std::io::Result<()> {
        let json = serde_json::to_vec(&msg)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        let len = (json.len() as u32).to_le_bytes();

        let mut stream = self.stream.lock().expect("cant lock stream to write");

        stream.write_all(&len)?;
        stream.write_all(&json)?;
        stream.flush()
    }

    fn recv_message<T: DeserializeOwned>(&self) -> std::io::Result<T> {
        let mut len_buf = [0u8; 4];

        let mut stream = self.stream.lock().expect("cant lock stream to write");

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
}

macro_rules! plenty_api_recv_function {
    ($fn_name:ident, $state_type:ty) => {
        fn $fn_name(&mut self) -> PlentyAPIResult<$state_type> {
            self.recv_message::<$state_type>().map_err(|e| {
                PlentyAPIError::FailToReceiveMessage(format!(
                    "unable to receive {} for [{}]: {:?}",
                    stringify!($state_type),
                    stringify!($fn_name),
                    e
                ))
            })
        }
    };
}

macro_rules! plenty_api_send_function {
    ($fn_name:ident, $state_type:ty) => {
        fn $fn_name(&self) -> PlentyAPIResult<$state_type> {
            self.send_message(ClientCommand::SelectSink(sink_id))
                .map_err(|e| {
                    PlentyAPIError::FailToSendMessage(format!(
                        "unable to send {} for [{}]: {:?}",
                        stringify!($state_type),
                        stringify!($fn_name),
                        e
                    ))
                })
        }
    };

    ($fn_name:ident, $($param_ident:ident : $param_type: ty), +, $state_type:ty) => {
        fn $fn_name(&mut self) -> PlentyAPIResult<$state_type> {
            self.recv_message::<$state_type>().map_err(|e| {
                PlentyAPIError::FailToSendMessage(format!(
                    "unable to send {} for [{}]: {:?}",
                    stringify!($state_type),
                    stringify!($fn_name),
                    e
                ))
            })
        }
    };
}

macro_rules! impl_api_methods {
    () => {};

    // SENDER: No params, no response
    ($fn_name:ident :: $command_variant:ident; $($rest:tt)*) => {
        fn $fn_name(&mut self) -> PlentyAPIResult<()> {
            self.send_message(ClientCommand::$command_variant)
                .map_err(|e| PlentyAPIError::FailToSendMessage(
                    format!("{}: {:?}", stringify!($fn_name), e)
                ))
        }
        impl_api_methods!($($rest)*);
    };

    // SENDER: Tuple params: set_volume(value: f32) -> SetVolume;
    ($fn_name:ident($($param:ident: $param_type:ty),+) :: $command_variant:ident; $($rest:tt)*) => {
        fn $fn_name(&mut self, $($param: $param_type),+) -> PlentyAPIResult<()> {
            self.send_message(ClientCommand::$command_variant($($param),+))
                .map_err(|e| PlentyAPIError::FailToSendMessage(
                    format!("{}: {:?}", stringify!($fn_name), e)
                ))
        }
        impl_api_methods!($($rest)*);
    };

    // SENDER: Struct params: add_word_mapping { word: String, song_index: usize } -> AddWordMapping;
    ($fn_name:ident { $($field:ident: $field_type:ty),+ } -> $command_variant:ident; $($rest:tt)*) => {
        fn $fn_name(&mut self, $($field: $field_type),+) -> PlentyAPIResult<()> {
            self.send_message(ClientCommand::$command_variant { $($field),+ })
                .map_err(|e| PlentyAPIError::FailToSendMessage(
                    format!("{}: {:?}", stringify!($fn_name), e)
                ))
        }
        impl_api_methods!($($rest)*);
    };

    // RECEIVER
    ($fn_name:ident -> $response_type:ty; $($rest:tt)*) => {
        fn $fn_name(&mut self) -> PlentyAPIResult<$response_type> {
            self.recv_message::<$response_type>()
                .map_err(|e| PlentyAPIError::FailToReceiveMessage(
                    format!("{}: {:?}", stringify!($fn_name), e)
                ))
        }
        impl_api_methods!($($rest)*);
    };

    // // Tuple params, with response
    // ($fn_name:ident($($param:ident: $param_type:ty),+) -> $command_variant:ident -> $response_type:ty; $($rest:tt)*) => {
    //     fn $fn_name(&mut self, $($param: $param_type),+) -> PlentyAPIResult<$response_type> {
    //         self.send_message(ClientCommand::$command_variant($($param),+))
    //             .map_err(|e| PlentyAPIError::FailToSendMessage(
    //                 format!("{}: {:?}", stringify!($fn_name), e)
    //             ))?;
    //         self.recv_message::<$response_type>()
    //             .map_err(|e| PlentyAPIError::FailToReceiveMessage(
    //                 format!("{}: {:?}", stringify!($fn_name), e)
    //             ))
    //     }
    //     impl_api_methods!($($rest)*);
    // };

    // // Struct params, with response
    // ($fn_name:ident { $($field:ident: $field_type:ty),+ } -> $command_variant:ident -> $response_type:ty; $($rest:tt)*) => {
    //     fn $fn_name(&mut self, $($field: $field_type),+) -> PlentyAPIResult<$response_type> {
    //         self.send_message(ClientCommand::$command_variant { $($field),+ })
    //             .map_err(|e| PlentyAPIError::FailToSendMessage(
    //                 format!("{}: {:?}", stringify!($fn_name), e)
    //             ))?;
    //         self.recv_message::<$response_type>()
    //             .map_err(|e| PlentyAPIError::FailToReceiveMessage(
    //                 format!("{}: {:?}", stringify!($fn_name), e)
    //             ))
    //     }
    //     impl_api_methods!($($rest)*);
    // };
}

impl<S: Write + Read> PlentyAPI for PlentyGlobalAPI<S> {
    // fn get_state(&self) -> PlentyAPIResult<DaemonState> {
    //     self.recv_message::<DaemonState>().map_err(|e| {
    //         PlentyAPIError::FailToReceiveMessage(format!(
    //             "unable to receive DaemonState for get_state: {:?}",
    //             e
    //         ))
    //     })
    // }

    // plenty_api_recv_function!(get_state, DaemonState);

    // plenty_api_recv_function!(get_client_command, ClientCommand);

    // plenty_api_recv_function!(get_daemon_event, DaemonEvent);

    // // plenty_api_send_function!(select_sink, sink_id: usize, SinkInfo);
    // // plenty_api_recv_function!(select_song, SongInfo);
    // plenty_api_recv_function!(select_song, ClientCommand::Play);

    impl_api_methods! {
        // receivers, always no params
        get_state -> DaemonState;
        get_daemon_event -> DaemonEvent;
        get_client_command -> ClientCommand;

        // sender, no params
        play :: Play;

        // senders, tuple-style params
        select_sink(sink_id: usize) :: SelectSink;
        select_song(song_id: usize) :: SelectSong;
        set_volume(value: f32) :: SetVolume;
        set_comfort_noise(value: f32) :: SetComfortNoise;
        set_eq_mid_boost(value: f32) :: SetEqMidBoost;
        add_song(song_id: String) :: AddSong;
        remove_song(song_id: usize) :: RemoveSong;
        refresh_sinks :: RefreshSinks;
        quit :: Quit;
        


        // // Struct-style (multi param)
        // add_word_mapping {
        //     word: String,
        //     song_index: usize,
        //     source_description: String,
        //     output_description: String
        // } -> AddWordMapping;
    }

    // fn select_sink(&mut self, sink_id: usize) -> PlentyAPIResult<()> {
    //     self.send_message(ClientCommand::SelectSink(sink_id))
    //         .map_err(|e| PlentyAPIError::FailToSendMessage(format!("")))
    // }

    // fn select_song(&mut self, song_id: usize) -> PlentyAPIResult<()> {
    //     todo!()
    // }

    // fn play(&mut self) -> PlentyAPIResult<()> {
    //     self.send_message(ClientCommand::Play).map_err(|e| {
    //         PlentyAPIError::FailToSendMessage(format!(
    //             "unable to send message of ClientCommand::Play on [play]: {}",
    //             e
    //         ))
    //     })
    // }

    // fn set_volume(&mut self, value: f32) -> PlentyAPIResult<()> {
    //     todo!()
    // }

    // fn set_comfort_noise(&mut self, value: f32) -> PlentyAPIResult<()> {
    //     todo!()
    // }

    // fn set_eq_mid_boost(&mut self, value: f32) -> PlentyAPIResult<()> {
    //     todo!()
    // }

    // fn add_song(&mut self, song_path: String) -> PlentyAPIResult<()> {
    //     todo!()
    // }

    // fn remove_song(&mut self, song_id: usize) -> PlentyAPIResult<()> {
    //     todo!()
    // }

    // fn refresh_sinks(&mut self) -> PlentyAPIResult<()> {
    //     todo!()
    // }

    // fn quit(&mut self) -> PlentyAPIResult<()> {
    //     todo!()
    // }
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
