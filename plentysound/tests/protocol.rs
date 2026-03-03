use std::io::{Cursor, Seek, SeekFrom};
use std::io::{Read, Write};
use std::rc::Rc;

use plentysound::protocol::{
    self, Blockable, DaemonEvent, DaemonState, PlentyAPI, PlentyAPIError, PlentyAPIResult,
    PlentyGlobalAPI,
};

struct MockStream {
    read_data: Cursor<Vec<u8>>,
    write_data: Vec<u8>,
    blocking: bool,
}

impl MockStream {
    fn new(data: Vec<u8>) -> Self {
        Self {
            read_data: Cursor::new(data),
            write_data: Vec::new(),
            blocking: false,
        }
    }

    fn empty() -> Self {
        Self::new(Vec::new())
    }
}

impl Read for MockStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.read_data.read(buf)
    }
}

impl Write for MockStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.write_data.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Blockable for MockStream {
    fn set_blocking_mode(&mut self, blocking: bool) -> std::io::Result<()> {
        self.blocking = blocking;
        Ok(())
    }
}

// #[test]
// fn serialize_command_message_with_helpers() {
//     let mock_stream = MockStream::new(vec![]);
//     let mut global_api = protocol::PlentyGlobalAPI::new(mock_stream);

//     global_api
//         .blocking()
//         .select_song(1)
//         .expect("can't send select_song message");

//     stream.seek(SeekFrom::Start(0)).expect("seek failed");

//     let mut buff = String::new();

//     stream
//         .read_to_string(&mut buff)
//         .expect("fail to read to string");

//     assert_eq!(buff, String::from("\u{10}\0\0\0{\"SelectSong\":1}"));
// }

#[test]
fn test_blocking_api() {
    let state = DaemonState::default();
    let event = DaemonEvent::State(state);
    let json = serde_json::to_vec(&event).unwrap();
    let len = (json.len() as u32).to_le_bytes();

    let mut data = Vec::new();
    data.extend_from_slice(&len);
    data.extend_from_slice(&json);

    let mock_stream = MockStream::new(data);
    let api = PlentyGlobalAPI::new(mock_stream);

    let received = api.blocking().get_daemon_event().unwrap();
    assert!(matches!(received, Some(DaemonEvent::State(_))));
}

#[test]
fn test_nonblocking_api_empty() {
    let mock_stream = MockStream::empty();
    let api = PlentyGlobalAPI::new(mock_stream);

    let event = api.nonblocking().get_daemon_event().unwrap();
    assert_eq!(event, None);
}

#[test]
fn test_mode_switching() {
    let mock_stream = MockStream::empty();
    let api = PlentyGlobalAPI::new(mock_stream);

    let _ = api.blocking().get_daemon_event();
    let _ = api.nonblocking().get_daemon_event();
    let _ = api.blocking().get_daemon_event();
}
