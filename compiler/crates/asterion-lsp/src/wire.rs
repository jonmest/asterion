//! Messages on a stream: a header with `Content-Length`, an empty line, and that many bytes of
//! JSON, as the protocol frames them.

use std::io::{self, BufRead, BufReader, Read, Write};

/// How many bytes are read at once: enough for the messages that pile up while a package is
/// analyzed, so that [`Reader::has_waiting`] sees them.
const CAPACITY: usize = 1024 * 1024;

/// The longest message that is read. A longer one is skipped.
const LONGEST: usize = 256 * 1024 * 1024;

/// What came next on the stream.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Frame {
    /// The bytes of one message.
    Message(Vec<u8>),
    /// A header without a length, or a message that is too long. It was skipped.
    Broken,
    /// The stream ended.
    End,
}

/// Reads messages.
pub(crate) struct Reader<R> {
    input: BufReader<R>,
}

impl<R: Read> Reader<R> {
    pub(crate) fn new(input: R) -> Self {
        Self {
            input: BufReader::with_capacity(CAPACITY, input),
        }
    }

    /// Whether bytes of another message have already arrived, so that reading it does not wait for
    /// the editor. Only what was read with the last message counts: that needs no second thread
    /// and nothing that only some systems have.
    pub(crate) fn has_waiting(&self) -> bool {
        !self.input.buffer().is_empty()
    }

    /// Reads the next message.
    ///
    /// # Errors
    /// If the stream cannot be read.
    pub(crate) fn next(&mut self) -> io::Result<Frame> {
        let mut length = None;
        let mut has_header = false;
        let mut line = Vec::new();
        loop {
            line.clear();
            if self.input.read_until(b'\n', &mut line)? == 0 {
                return Ok(Frame::End);
            }
            let text = String::from_utf8_lossy(&line);
            let text = text.trim();
            if text.is_empty() {
                // An empty line before any header is a stray line break.
                if has_header {
                    break;
                }
                continue;
            }
            has_header = true;
            if let Some((name, value)) = text.split_once(':')
                && name.trim().eq_ignore_ascii_case("content-length")
            {
                length = Some(value.trim().parse::<usize>().ok());
            }
        }
        let Some(Some(length)) = length else {
            return Ok(Frame::Broken);
        };
        if length > LONGEST {
            let length = u64::try_from(length).unwrap_or(u64::MAX);
            io::copy(&mut (&mut self.input).take(length), &mut io::sink())?;
            return Ok(Frame::Broken);
        }
        let mut body = vec![0; length];
        match self.input.read_exact(&mut body) {
            Ok(()) => Ok(Frame::Message(body)),
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(Frame::End),
            Err(error) => Err(error),
        }
    }
}

/// Writes one message.
///
/// # Errors
/// If the stream cannot be written.
pub(crate) fn write(output: &mut impl Write, body: &str) -> io::Result<()> {
    write!(output, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    output.flush()
}

#[cfg(test)]
mod tests {
    use super::{Frame, Reader, write};

    #[test]
    fn messages_are_framed_by_their_length() {
        let mut written = Vec::new();
        write(&mut written, "{\"a\":\"ä\"}").unwrap();
        write(&mut written, "{}").unwrap();
        assert!(written.starts_with(b"Content-Length: 10\r\n\r\n{\"a\""));
        let mut reader = Reader::new(written.as_slice());
        assert_eq!(
            reader.next().unwrap(),
            Frame::Message("{\"a\":\"ä\"}".into())
        );
        assert!(reader.has_waiting());
        assert_eq!(reader.next().unwrap(), Frame::Message(b"{}".to_vec()));
        assert!(!reader.has_waiting());
        assert_eq!(reader.next().unwrap(), Frame::End);
    }

    #[test]
    fn other_headers_and_broken_frames_are_survived() {
        let input = "Content-Type: application/vscode-jsonrpc; charset=utf-8\r\ncontent-length: 2\r\n\r\n{}\
                     X-Other: 1\r\n\r\nContent-Length: 3\r\n\r\n{}";
        let mut reader = Reader::new(input.as_bytes());
        assert_eq!(reader.next().unwrap(), Frame::Message(b"{}".to_vec()));
        assert_eq!(reader.next().unwrap(), Frame::Broken);
        // The stream ends inside the last message.
        assert_eq!(reader.next().unwrap(), Frame::End);
    }
}
