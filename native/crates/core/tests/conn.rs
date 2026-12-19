use dawsha_core::conn::{Conn, ConnError};
use dawsha_core::frame::{encode as frame, PROTOCOL_VERSION};
use dawsha_core::ids::SessionId;
use dawsha_core::message::{encode, Message};
use std::io::Cursor;

#[test]
fn writes_then_reads_messages_in_order() {
    let mut out = Vec::new();
    {
        let mut c = Conn::new(Cursor::new(Vec::new()), &mut out, 1024);
        c.send(&Message::Welcome { generation: 3 }).unwrap();
        c.send(&Message::Bye).unwrap();
    }
    let mut c = Conn::new(Cursor::new(out), Vec::new(), 1024);
    assert_eq!(c.recv().unwrap(), Some(Message::Welcome { generation: 3 }));
    assert_eq!(c.recv().unwrap(), Some(Message::Bye));
    assert_eq!(c.recv().unwrap(), None);
}

#[test]
fn reads_a_frame_that_arrives_in_pieces() {
    struct Trickle(Vec<u8>, usize);
    impl std::io::Read for Trickle {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.1 >= self.0.len() || buf.is_empty() {
                return Ok(0);
            }
            buf[0] = self.0[self.1];
            self.1 += 1;
            Ok(1)
        }
    }
    let bytes = frame(
        &encode(&Message::Input {
            session: SessionId(2),
            bytes: b"hello".to_vec(),
        }),
        1024,
    )
    .unwrap();
    let mut c = Conn::new(Trickle(bytes, 0), Vec::new(), 1024);
    assert_eq!(
        c.recv().unwrap(),
        Some(Message::Input {
            session: SessionId(2),
            bytes: b"hello".to_vec()
        })
    );
}

#[test]
fn eof_in_the_middle_of_a_frame_is_an_error() {
    let mut bytes = frame(&encode(&Message::Bye), 1024).unwrap();
    bytes.push(PROTOCOL_VERSION);
    let mut c = Conn::new(Cursor::new(bytes), Vec::new(), 1024);
    assert_eq!(c.recv().unwrap(), Some(Message::Bye));
    assert!(matches!(c.recv(), Err(ConnError::UnexpectedEof)));
}

#[test]
fn oversized_or_bad_frames_and_messages_are_errors() {
    let big = frame(
        &encode(&Message::Input {
            session: SessionId(1),
            bytes: vec![0; 100],
        }),
        1024,
    )
    .unwrap();
    assert!(matches!(
        Conn::new(Cursor::new(big), Vec::new(), 16).recv(),
        Err(ConnError::Frame(_))
    ));
    let junk = frame(&[99], 1024).unwrap();
    assert!(matches!(
        Conn::new(Cursor::new(junk), Vec::new(), 1024).recv(),
        Err(ConnError::Message(_))
    ));
}

#[test]
fn send_refuses_a_message_over_the_limit() {
    let mut c = Conn::new(Cursor::new(Vec::new()), Vec::new(), 8);
    assert!(matches!(
        c.send(&Message::Input {
            session: SessionId(1),
            bytes: vec![0; 64]
        }),
        Err(ConnError::Frame(_))
    ));
}
