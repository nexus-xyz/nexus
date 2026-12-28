//! The zbus this crate uses (6.9 or later) keeps its connection when a message has a header field or a flag it does not
//! know (RUSTSEC-2026-0724). The published zbus 5.19.0 fails these tests. A socket plays the bus, so each message has
//! exactly the bytes written here. zbus 6 has no blocking API, so the tests drive the async one with `zbus::block_on`.

#![allow(clippy::unwrap_used)]

use std::io::{IoSlice, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use zbus::{Connection, block_on, connection::Builder};

const METHOD_RETURN: u8 = 2;
const SIGNAL: u8 = 4;
/// A code that the D-Bus specification does not define.
const UNKNOWN: u8 = 200;

/// A header field: its code, and its value as D-Bus writes it, with the signature first.
type Field<'a> = (u8, &'a [u8]);

/// A little-endian message with a string for a body. `fields` come before the ones it needs.
fn message(kind: u8, flags: u8, fields: &[Field], reply_to: u32, body: &str) -> Vec<u8> {
    let mut header = Vec::new();
    let mut add = |code: u8, value: &[u8]| {
        header.resize(header.len().next_multiple_of(8), 0);
        header.push(code);
        header.extend_from_slice(value);
    };
    for (code, value) in fields {
        add(*code, value);
    }
    if kind == SIGNAL {
        add(1, b"\x01o\x00\x01\x00\x00\x00/\x00");
        add(2, b"\x01s\x00\x03\x00\x00\x00a.b\x00");
        add(3, b"\x01s\x00\x01\x00\x00\x00S\x00");
    } else {
        add(5, &[&b"\x01u\x00"[..], &reply_to.to_le_bytes()].concat());
    }
    add(8, b"\x01g\x00\x01s\x00");

    let mut bytes = vec![b'l', kind, flags, 1];
    bytes.extend((body.len() as u32 + 5).to_le_bytes());
    bytes.extend(7u32.to_le_bytes());
    bytes.extend((header.len() as u32).to_le_bytes());
    bytes.extend(header);
    bytes.resize(bytes.len().next_multiple_of(8), 0);
    bytes.extend((body.len() as u32).to_le_bytes());
    bytes.extend(body.as_bytes());
    bytes.push(0);
    bytes
}

/// Reads up to the end of `line`, one byte at a time, so nothing after it is taken.
fn read_line(bus: &mut UnixStream, line: &str) {
    let mut read = Vec::new();
    while !read.ends_with(line.as_bytes()) {
        let mut byte = [0];
        bus.read_exact(&mut byte).unwrap();
        read.push(byte[0]);
    }
}

/// Reads one method call and gives its serial number.
fn read_call(bus: &mut UnixStream) -> u32 {
    let mut start = [0; 16];
    bus.read_exact(&mut start).unwrap();
    let number = |at: usize| u32::from_le_bytes(start[at..at + 4].try_into().unwrap());
    let rest = (number(12) as usize).next_multiple_of(8) + number(4) as usize;
    bus.read_exact(&mut vec![0; rest]).unwrap();
    number(8)
}

/// A bus that accepts one program and answers each of its calls with the next of `replies`: flags and extra fields.
/// `early` goes out with the end of the handshake and with a file descriptor, before the program made a call.
fn bus(early: Vec<u8>, replies: Vec<(u8, Vec<Field<'static>>)>) -> (Connection, JoinHandle<()>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bus");
    let listener = UnixListener::bind(&path).unwrap();
    let bus = thread::spawn(move || {
        let (mut bus, _) = listener.accept().unwrap();
        bus.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        read_line(&mut bus, "\r\n");
        bus.write_all(b"OK 0123456789abcdef0123456789abcdef\r\n").unwrap();
        read_line(&mut bus, "BEGIN\r\n");
        let hello = read_call(&mut bus);

        let mut bytes = b"AGREE_UNIX_FD\r\n".to_vec();
        bytes.extend(message(METHOD_RETURN, 0, &[], hello, ":1.1"));
        if early.is_empty() {
            bus.write_all(&bytes).unwrap();
        } else {
            bytes.extend(&early);
            let file = std::fs::File::open("/dev/null").unwrap();
            let fds = [file.as_fd()];
            let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
            let mut control = SendAncillaryBuffer::new(&mut space);
            assert!(control.push(SendAncillaryMessage::ScmRights(&fds)));
            let sent = sendmsg(&bus, &[IoSlice::new(&bytes)], &mut control, SendFlags::empty()).unwrap();
            assert_eq!(sent, bytes.len());
        }

        for (at, (flags, fields)) in replies.iter().enumerate() {
            let call = read_call(&mut bus);
            let reply = message(METHOD_RETURN, *flags, fields, call, &format!("reply {at}"));
            bus.write_all(&reply).unwrap();
        }
    });

    let address = format!("unix:path={}", path.display());
    let connection = block_on(Builder::address(address.as_str()).build()).unwrap();
    (connection, bus)
}

fn call(connection: &Connection) -> zbus::Result<String> {
    block_on(connection.call_method(Some("a.b"), "/", Some("a.b"), "Call", &()))?
        .body()
        .deserialize()
}

/// The program gets a reply with this header, and the plain one after it.
#[track_caller]
fn stays_connected(flags: u8, fields: Vec<Field<'static>>) {
    let (connection, bus) = bus(Vec::new(), vec![(flags, fields), (0, Vec::new())]);
    assert_eq!(call(&connection).unwrap(), "reply 0");
    assert_eq!(call(&connection).unwrap(), "reply 1");
    bus.join().unwrap();
}

#[test]
fn an_unknown_header_field_is_ignored() {
    stays_connected(0, vec![(UNKNOWN, b"\x01s\x00\x02\x00\x00\x00hi\x00")]);
}

#[test]
fn unknown_header_fields_of_every_kind_are_ignored() {
    // Each value starts 1 byte after an 8-byte boundary.
    stays_connected(
        0,
        vec![
            // a byte, and a variant that holds one
            (UNKNOWN, b"\x01y\x00\x07"),
            (UNKNOWN, b"\x01v\x00\x01y\x00\x07"),
            // an empty array of strings, and an array of two bytes
            (10, b"\x02as\x00\x00\x00\x00\x00\x00\x00\x00"),
            (11, b"\x02ay\x00\x00\x00\x00\x02\x00\x00\x00\x01\x02"),
            // a structure of a byte and a number
            (12, b"\x04(yu)\x00\x00\x07\x00\x00\x00\x09\x00\x00\x00"),
            // a dict with one entry, from a byte to a byte
            (13, b"\x05a{yy}\x00\x02\x00\x00\x00\x00\x00\x00\x00\x01\x02"),
            // the same code again
            (13, b"\x01b\x00\x01\x00\x00\x00"),
        ],
    );
}

#[test]
fn an_unknown_header_field_with_a_missing_file_descriptor_is_ignored() {
    stays_connected(0, vec![(UNKNOWN, b"\x01h\x00\x05\x00\x00\x00")]);
    // The same inside an array.
    stays_connected(
        0,
        vec![(UNKNOWN, b"\x02ah\x00\x00\x00\x00\x04\x00\x00\x00\x05\x00\x00\x00")],
    );
}

#[test]
fn an_unknown_flag_is_ignored() {
    stays_connected(0x80, Vec::new());
    stays_connected(0xf8, Vec::new());
}

/// zbus reads the header in a second place when file descriptors came with the end of the handshake.
#[test]
fn an_early_message_with_a_file_descriptor_is_read() {
    let one_descriptor: Field = (9, b"\x01u\x00\x01\x00\x00\x00");
    for unknown in [&b"\x01s\x00\x02\x00\x00\x00hi\x00"[..], b"\x01h\x00\x05\x00\x00\x00"] {
        let early = message(SIGNAL, 0x80, &[(UNKNOWN, unknown), one_descriptor], 0, "early");
        let (connection, bus) = bus(early, vec![(0, Vec::new())]);
        assert_eq!(call(&connection).unwrap(), "reply 0");
        bus.join().unwrap();
    }
}

/// The specification calls code 0 invalid, so a message with it still ends the connection.
#[test]
fn header_field_code_0_is_an_error() {
    let (connection, bus) = bus(Vec::new(), vec![(0, vec![(0, b"\x01y\x00\x07")])]);
    assert!(call(&connection).is_err());
    bus.join().unwrap();
}
