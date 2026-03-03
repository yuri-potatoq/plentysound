use std::io::{Cursor, Seek, SeekFrom};
use std::io::{Read, Write};
use std::rc::Rc;

use plentysound::protocol::{self, PlentyAPI, PlentyAPIError, PlentyAPIResult};

#[test]
fn serialize_command_message_raw() {
    let mut stream = Cursor::new(vec![]);
    let msg = protocol::ClientCommand::SelectSong(1);

    protocol::send_message(&mut stream, &msg).expect("send failed");

    stream.seek(SeekFrom::Start(0)).expect("seek failed");

    let mut buff = String::new();

    stream
        .read_to_string(&mut buff)
        .expect("fail to read to string");

    assert_eq!(buff, String::from("\u{10}\0\0\0{\"SelectSong\":1}"));
}

#[test]
fn serialize_command_message_with_helpers() {
    let mut stream = Rc::new(Cursor::new(vec![]));
    let mut stream = Rc::get_mut(&mut stream).unwrap();
    let mut global_api = protocol::PlentyGlobalAPI::new(&mut stream);

    global_api
        .select_song(1)
        .expect("can't send select_song message");

    stream.seek(SeekFrom::Start(0)).expect("seek failed");

    let mut buff = String::new();

    stream
        .read_to_string(&mut buff)
        .expect("fail to read to string");

    assert_eq!(buff, String::from("\u{10}\0\0\0{\"SelectSong\":1}"));
}
