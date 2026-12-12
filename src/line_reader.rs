//! Buffered line reader for the Assuan protocol.
//!
//! Reads lines from an [`io::Read`] source, enforcing the 1000-byte line length
//! limit specified by the Assuan specification. Uses a fixed internal buffer —
//! zero allocations on the hot path.

use std::io::{self, Read};

use crate::MAX_LINE_SIZE;
use crate::error::{Error, ErrorCode};

/// Buffered line reader with a fixed internal buffer.
///
/// Reads one line at a time from an [`io::Read`] source. Lines are delimited by
/// `\n`. The trailing `\n` is stripped from the returned slice. The returned
/// `&mut [u8]` borrows from the internal buffer and is valid until the next
/// call to [`read`](Self::read).
///
/// Returns a mutable slice so that callers (e.g., [`Request::parse`]) can
/// decode percent-encoded data in-place without allocation.
///
/// Lines longer than [`MAX_LINE_SIZE`] (1000 bytes) cause an
/// `ErrorCode::ASS_LINE_TOO_LONG` error return.
pub struct LineReader<R: Read> {
    /// The underlying reader.
    reader: R,

    /// Internal buffer for reading lines.
    buffer: [u8; MAX_LINE_SIZE],

    /// Index of the first unconsumed byte; bytes before it have been returned.
    /// Compaction only happens when the buffer is full, so a returned line is
    /// never memmove'd on the hot path.
    start: usize,

    /// One past the last valid byte in the buffer.
    bytes_read: usize,

    /// Index to resume newline scanning (avoids rescanning already-scanned bytes).
    scan_pos: usize,
}

impl<R: Read> Read for LineReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.reader.read(buf)
    }
}

impl<R: Read> LineReader<R> {
    /// Create a new line reader wrapping the given reader.
    pub fn new(reader: R) -> Self {
        Self {
            reader,
            buffer: [0u8; MAX_LINE_SIZE],
            start: 0,
            bytes_read: 0,
            scan_pos: 0,
        }
    }

    /// Read one line from the underlying reader.
    ///
    /// Returns `Ok(None)` on clean EOF (no partial data). Returns the line
    /// without trailing `\n` or `\r\n`. The returned slice is valid until the
    /// next call to `read`.
    ///
    /// Returns `ASS_LINE_TOO_LONG` error if a line exceeds [`MAX_LINE_SIZE`].
    pub fn read(&mut self) -> Result<Option<&mut [u8]>, Error> {
        loop {
            // Return a complete line if one is buffered. The line spans
            // `[start, newline)`; `start` then advances past the newline. No
            // memmove happens here — consumed bytes are skipped via `start`,
            // and the buffer is only compacted when it fills up.
            if let Some(rel) = self.buffer[self.scan_pos..self.bytes_read]
                .iter()
                .position(|&b| b == b'\n')
            {
                let newline = self.scan_pos + rel;
                let line_start = self.start;
                self.start = newline + 1;
                self.scan_pos = newline + 1;
                let line_end = strip_cr(&self.buffer[line_start..newline]) + line_start;
                return Ok(Some(&mut self.buffer[line_start..line_end]));
            }
            // No newline in the unscanned region; remember where to resume.
            self.scan_pos = self.bytes_read;

            // Buffer full with no terminated line: reclaim consumed bytes if
            // possible, otherwise the line exceeds MAX_LINE_SIZE.
            if self.bytes_read >= MAX_LINE_SIZE {
                if self.start > 0 {
                    let consumed = self.start;
                    self.buffer.copy_within(consumed..self.bytes_read, 0);
                    self.bytes_read -= consumed;
                    self.start = 0;
                    self.scan_pos -= consumed;
                } else {
                    return Err(Error::new(ErrorCode::ASS_LINE_TOO_LONG, "line too long"));
                }
            }

            let n = match self.reader.read(&mut self.buffer[self.bytes_read..]) {
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            };

            if n == 0 {
                // EOF.
                if self.start == self.bytes_read {
                    return Ok(None);
                }
                // Partial line at EOF — return it (some implementations do this).
                let from = self.start;
                let end = self.bytes_read;
                self.start = 0;
                self.bytes_read = 0;
                self.scan_pos = 0;
                return Ok(Some(&mut self.buffer[from..end]));
            }

            self.bytes_read += n;
        }
    }
}

/// Strip a trailing `\r` from a byte slice, returning the new length.
fn strip_cr(s: &[u8]) -> usize {
    if s.last() == Some(&b'\r') {
        s.len() - 1
    } else {
        s.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nothing() {
        let mut reader = LineReader::new(io::Cursor::new(b"" as &[u8]));
        assert!(reader.read().unwrap().is_none());
    }

    #[test]
    fn reads_one_line() {
        let mut reader = LineReader::new(io::Cursor::new(b"a line\n" as &[u8]));
        let line = reader.read().unwrap().unwrap();
        assert_eq!(line, b"a line");
    }

    #[test]
    fn reads_two_lines() {
        let mut reader = LineReader::new(io::Cursor::new(b"line1\nline2\n" as &[u8]));

        let line1 = reader.read().unwrap().unwrap();
        assert_eq!(line1, b"line1");

        let line2 = reader.read().unwrap().unwrap();
        assert_eq!(line2, b"line2");
    }

    #[test]
    fn reads_line_then_eof() {
        let mut reader = LineReader::new(io::Cursor::new(b"a line\n" as &[u8]));

        let line = reader.read().unwrap().unwrap();
        assert_eq!(line, b"a line");

        let line2 = reader.read().unwrap();
        assert!(line2.is_none());
    }

    #[test]
    fn errors_on_line_too_long() {
        let long_line = vec![b'x'; MAX_LINE_SIZE + 1];
        let mut reader = LineReader::new(io::Cursor::new(long_line));
        assert!(matches!(
            reader.read(),
            Err(Error {
                code: ErrorCode::ASS_LINE_TOO_LONG,
                ..
            })
        ));
    }

    #[test]
    fn reads_partial_line_at_eof() {
        let mut reader = LineReader::new(io::Cursor::new(b"partial" as &[u8]));
        let line = reader.read().unwrap().unwrap();
        assert_eq!(line, b"partial");
    }

    #[test]
    fn strips_crlf() {
        let mut reader = LineReader::new(io::Cursor::new(b"a line\r\n" as &[u8]));
        let line = reader.read().unwrap().unwrap();
        assert_eq!(line, b"a line");
    }

    #[test]
    fn strips_lf_only() {
        let mut reader = LineReader::new(io::Cursor::new(b"a line\n" as &[u8]));
        let line = reader.read().unwrap().unwrap();
        assert_eq!(line, b"a line");
    }

    #[test]
    fn crlf_two_lines() {
        let mut reader = LineReader::new(io::Cursor::new(b"line1\r\nline2\r\n" as &[u8]));

        let line1 = reader.read().unwrap().unwrap();
        assert_eq!(line1, b"line1");

        let line2 = reader.read().unwrap().unwrap();
        assert_eq!(line2, b"line2");
    }
}
