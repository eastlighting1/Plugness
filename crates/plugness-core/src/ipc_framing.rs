//! Incremental IPC JSONL framing, not a socket or authentication boundary.
//! The caller sets read deadlines and processes each returned frame before
//! feeding the unconsumed suffix. UTF-8/JSON validation belongs to ipc_wire.
use plugness_ir::ipc_wire::MAX_LINE_BYTES;

/// No Debug: buffered bytes may contain operator or session credentials.
#[derive(Default)]
pub struct Decoder {
    buffer: Vec<u8>,
    terminal: bool,
}
/// At most one frame, including LF. No Debug because a frame may hold secrets.
pub struct Step {
    pub consumed: usize,
    pub frame: Option<Vec<u8>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    LineTooLong,
    PartialEof,
    Closed,
}
impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn is_closed(&self) -> bool {
        self.terminal
    }
    pub fn buffered_len(&self) -> usize {
        self.buffer.len()
    }
    fn close(&mut self) {
        // Release the allocation, not just its length. This is not a secure
        // erasure claim: transport owners still control returned frame bytes.
        self.buffer = Vec::new();
        self.terminal = true;
    }
    /// Consume only through the first LF. Even an arbitrarily large chunk
    /// never creates an unbounded collection of frames or copies its suffix.
    pub fn feed(&mut self, input: &[u8]) -> Result<Step, Error> {
        if self.terminal {
            return Err(Error::Closed);
        }
        let remaining = MAX_LINE_BYTES - self.buffer.len();
        // Search no farther than the line budget plus one detection byte.
        let scan_len = input.len().min(remaining.saturating_add(1));
        let newline = input[..scan_len].iter().position(|byte| *byte == b'\n');
        let consumed = newline.map_or(scan_len, |position| position + 1);
        if consumed > remaining || (newline.is_none() && consumed == remaining && consumed != 0) {
            // A full budget without LF cannot become a permitted frame.
            self.close();
            return Err(Error::LineTooLong);
        }
        // Grow geometrically within the frame cap, avoiding repeated copies
        // when the peer delivers one byte at a time.
        let needed = self.buffer.len() + consumed;
        if needed > self.buffer.capacity() {
            let target = needed
                .max(self.buffer.capacity().saturating_mul(2))
                .min(MAX_LINE_BYTES);
            self.buffer.reserve_exact(target - self.buffer.len());
        }
        self.buffer.extend_from_slice(&input[..consumed]);
        let frame = newline.map(|_| std::mem::take(&mut self.buffer));
        Ok(Step { consumed, frame })
    }
    /// Clean EOF closes the decoder too; partial EOF never yields a frame.
    pub fn finish(&mut self) -> Result<(), Error> {
        if self.terminal {
            return Err(Error::Closed);
        }
        let partial = !self.buffer.is_empty();
        self.close();
        if partial {
            Err(Error::PartialEof)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugness_ir::ipc_wire::{self, Frame, Message};

    #[test]
    fn utf8_split_and_multiple_frames_are_consumed_one_at_a_time() {
        let first = "{\"jsonrpc\":\"2.0\",\"method\":\"한글\"}\n".as_bytes();
        let split = first.iter().position(|byte| *byte >= 128).unwrap() + 1;
        let mut decoder = Decoder::new();
        let partial = decoder.feed(&first[..split]).unwrap();
        assert_eq!(partial.consumed, split);
        assert!(partial.frame.is_none());
        let second = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":null}\n";
        let joined = [first[split..].to_vec(), second.to_vec()].concat();
        let completed = decoder.feed(&joined).unwrap();
        assert_eq!(completed.consumed, first.len() - split);
        assert!(completed.frame.as_deref() == Some(first));
        assert!(matches!(
            ipc_wire::parse_line(completed.frame.as_ref().unwrap()),
            Ok(Frame::Single(Message::Notification { .. }))
        ));
        let next = decoder.feed(&joined[completed.consumed..]).unwrap();
        assert_eq!(next.consumed, second.len());
        assert!(next.frame.as_deref() == Some(second.as_slice()));
        assert_eq!(decoder.finish(), Ok(()));
        assert!(matches!(decoder.feed(b""), Err(Error::Closed)));
    }

    #[test]
    fn exact_limit_with_lf_succeeds_and_unterminated_full_budget_fails() {
        let mut decoder = Decoder::new();
        let prefix = vec![b' '; MAX_LINE_BYTES - 1];
        assert!(decoder.feed(&prefix).unwrap().frame.is_none());
        let step = decoder.feed(b"\nignored").unwrap();
        assert_eq!(step.consumed, 1);
        assert_eq!(step.frame.unwrap().len(), MAX_LINE_BYTES);
        assert_eq!(decoder.buffered_len(), 0);
        assert!(matches!(
            decoder.feed(&vec![b'x'; MAX_LINE_BYTES]),
            Err(Error::LineTooLong)
        ));
        assert!(decoder.is_closed());
        assert_eq!(decoder.buffer.capacity(), 0);
        assert!(matches!(decoder.feed(b"\n"), Err(Error::Closed)));
    }

    #[test]
    fn huge_chunk_returns_one_frame_or_closes_without_retaining_bytes() {
        let mut decoder = Decoder::new();
        let huge = vec![b'\n'; MAX_LINE_BYTES + 1];
        let first = decoder.feed(&huge).unwrap();
        assert_eq!(first.consumed, 1);
        assert_eq!(first.frame.unwrap().len(), 1);
        assert_eq!(decoder.buffer.capacity(), 0);
        assert!(matches!(
            decoder.feed(&vec![b'x'; MAX_LINE_BYTES + 1]),
            Err(Error::LineTooLong)
        ));
        assert_eq!(decoder.buffer.capacity(), 0);
    }

    #[test]
    fn partial_eof_and_empty_reads_never_emit_incomplete_data() {
        let mut decoder = Decoder::new();
        assert_eq!(decoder.feed(b"").unwrap().consumed, 0);
        assert!(
            decoder
                .feed(b"{\"token\":\"secret")
                .unwrap()
                .frame
                .is_none()
        );
        assert_eq!(decoder.finish(), Err(Error::PartialEof));
        assert_eq!(decoder.buffer.capacity(), 0);
        assert_eq!(decoder.finish(), Err(Error::Closed));
    }
}
