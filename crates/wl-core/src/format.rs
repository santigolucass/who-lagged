//! Crash-tolerant session file: `b"WLAG"`, u16 LE version, then frames of
//! u32 LE length + postcard bytes. The first frame is the header.
use crate::model::{Record, SessionHeader, FORMAT_VERSION};
use std::io::{self, BufWriter, Read, Write};

const MAGIC: &[u8; 4] = b"WLAG";
const MAX_FRAME: usize = 16 * 1024 * 1024;

#[derive(Debug)]
pub enum FormatError {
    BadMagic,
    UnsupportedVersion(u16),
    BadHeader,
    Io(io::Error),
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FormatError::BadMagic => write!(f, "not a Who Lagged? session file"),
            FormatError::UnsupportedVersion(v) => write!(f, "unsupported session file version {v}"),
            FormatError::BadHeader => write!(f, "session header is damaged"),
            FormatError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for FormatError {}

impl From<io::Error> for FormatError {
    fn from(e: io::Error) -> Self {
        FormatError::Io(e)
    }
}

pub struct SessionWriter<W: Write> {
    out: BufWriter<W>,
}

impl<W: Write> SessionWriter<W> {
    pub fn new(w: W, header: &SessionHeader) -> io::Result<Self> {
        let mut out = BufWriter::with_capacity(64 * 1024, w);
        out.write_all(MAGIC)?;
        out.write_all(&FORMAT_VERSION.to_le_bytes())?;
        let mut s = SessionWriter { out };
        s.write_frame(header)?;
        Ok(s)
    }

    /// Continues a complete session file (opened for append): writes records only, no header.
    pub fn append(w: W) -> Self {
        SessionWriter { out: BufWriter::with_capacity(4 * 1024, w) }
    }

    pub fn write(&mut self, rec: &Record) -> io::Result<()> {
        self.write_frame(rec)
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }

    /// Flushes and returns the underlying writer.
    pub fn into_inner(self) -> io::Result<W> {
        self.out.into_inner().map_err(|e| e.into_error())
    }

    fn write_frame<T: serde::Serialize>(&mut self, v: &T) -> io::Result<()> {
        let bytes = postcard::to_stdvec(v).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        self.out.write_all(&(bytes.len() as u32).to_le_bytes())?;
        self.out.write_all(&bytes)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub header: SessionHeader,
    pub records: Vec<Record>,
    /// True when the file ended with an incomplete or damaged record (e.g. after a crash).
    pub truncated: bool,
}

/// Reads a session. Never fails on a damaged tail: it keeps every complete record.
pub fn read_session(mut r: impl Read) -> Result<Session, FormatError> {
    let mut data = Vec::new();
    r.read_to_end(&mut data)?;
    if data.len() < 6 || &data[0..4] != MAGIC {
        return Err(FormatError::BadMagic);
    }
    let version = u16::from_le_bytes([data[4], data[5]]);
    if version != FORMAT_VERSION {
        return Err(FormatError::UnsupportedVersion(version));
    }
    let mut pos = 6;
    let header_bytes = next_frame(&data, &mut pos).ok_or(FormatError::BadHeader)?;
    let header: SessionHeader = postcard::from_bytes(header_bytes).map_err(|_| FormatError::BadHeader)?;

    let mut records = Vec::new();
    let mut truncated = false;
    while pos < data.len() {
        match next_frame(&data, &mut pos).and_then(|b| postcard::from_bytes::<Record>(b).ok()) {
            Some(rec) => records.push(rec),
            None => {
                truncated = true;
                break;
            }
        }
    }
    Ok(Session { header, records, truncated })
}

fn next_frame<'a>(data: &'a [u8], pos: &mut usize) -> Option<&'a [u8]> {
    let len_bytes = data.get(*pos..*pos + 4)?;
    let len = u32::from_le_bytes(len_bytes.try_into().ok()?) as usize;
    if len > MAX_FRAME {
        return None;
    }
    let body = data.get(*pos + 4..*pos + 4 + len)?;
    *pos += 4 + len;
    Some(body)
}
