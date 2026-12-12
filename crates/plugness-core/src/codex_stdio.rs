//! Bounded Codex stdio framing. Process supervision/deadlines and separate
//! stderr draining belong to the driver, not this blocking I/O primitive.
use plugness_ir::codex_wire::{self, Message};
use std::io::{self, BufRead, Write};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Wire(codex_wire::Error),
    TooLarge,
    Truncated,
    InvalidLimit,
}
/// Clean EOF at a frame boundary is None; partial EOF is never a message.
pub fn read<R: BufRead>(reader: &mut R, max_line: usize) -> Result<Option<Message>, Error> {
    if max_line == 0 || max_line > codex_wire::MAX_LINE_BYTES {
        return Err(Error::InvalidLimit);
    }
    let mut bytes = Vec::new();
    loop {
        let available = reader.fill_buf().map_err(Error::Io)?;
        if available.is_empty() {
            return if bytes.is_empty() {
                Ok(None)
            } else {
                Err(Error::Truncated)
            };
        }
        let newline = available.iter().position(|byte| *byte == b'\n');
        let take = newline.map_or(available.len(), |at| at + 1);
        if take > max_line.saturating_sub(bytes.len()) {
            return Err(Error::TooLarge);
        }
        bytes.extend_from_slice(&available[..take]);
        reader.consume(take);
        if newline.is_some() {
            break;
        }
    }
    codex_wire::parse_line(&bytes)
        .map(Some)
        .map_err(Error::Wire)
}
/// Encoding is completed before any bytes are written. A write/flush failure
/// requires closing the connection, never treating the frame as acknowledged.
pub fn write<W: Write>(writer: &mut W, message: &Message) -> Result<(), Error> {
    let bytes = message.encode_line().map_err(Error::Wire)?;
    writer.write_all(&bytes).map_err(Error::Io)?;
    writer.flush().map_err(Error::Io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufReader, Cursor};
    #[test]
    fn fragmented_frames_preserve_the_next_message_and_clean_eof() {
        let bytes = b"{\"id\":1,\"result\":{}}\n{\"method\":\"turn/started\",\"params\":{}}\n";
        let mut reader = BufReader::with_capacity(3, Cursor::new(bytes));
        assert!(matches!(
            read(&mut reader, 256).unwrap(),
            Some(Message::Response { .. })
        ));
        assert!(matches!(
            read(&mut reader, 256).unwrap(),
            Some(Message::Notification { .. })
        ));
        assert!(read(&mut reader, 256).unwrap().is_none());
    }
    #[test]
    fn partial_and_oversized_frames_fail_without_accepting_a_prefix() {
        assert!(matches!(
            read(&mut Cursor::new(b"{\"id\":1}"), 256),
            Err(Error::Truncated)
        ));
        assert!(matches!(
            read(&mut Cursor::new(b"{\"method\":\"event\"}\n"), 5),
            Err(Error::TooLarge)
        ));
        assert!(matches!(
            read(&mut Cursor::new(b""), 0),
            Err(Error::InvalidLimit)
        ));
        assert!(matches!(
            read(&mut Cursor::new(b"\n"), 256),
            Err(Error::Wire(_))
        ));
    }
    #[test]
    fn output_is_jsonl_and_flush_failure_is_not_success() {
        let message =
            codex_wire::parse_line(b"{\"method\":\"initialized\",\"params\":{}}\n").unwrap();
        let mut bytes = Vec::new();
        write(&mut bytes, &message).unwrap();
        assert_eq!(bytes.last(), Some(&b'\n'));
        assert!(!String::from_utf8(bytes).unwrap().contains("jsonrpc"));
        struct FailsFlush;
        impl Write for FailsFlush {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"))
            }
        }
        assert!(matches!(
            write(&mut FailsFlush, &message),
            Err(Error::Io(_))
        ));
    }
}
