//! Bounded body buffering: bytes stay in memory up to a limit, then the whole
//! body moves to a temp file and every further write goes straight to disk.

use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};

use sendrook_model::ResponseBody;
use tempfile::NamedTempFile;

use crate::HttpError;

pub(crate) struct SpillWriter {
    limit: u64,
    len: u64,
    memory: Vec<u8>,
    /// Deleted on drop unless kept by `into_body`.
    file: Option<NamedTempFile>,
}

impl SpillWriter {
    pub(crate) fn new(limit: u64) -> Self {
        Self {
            limit,
            len: 0,
            memory: Vec::new(),
            file: None,
        }
    }

    pub(crate) fn len(&self) -> u64 {
        self.len
    }

    /// The final response body; a spilled file is kept and owned by the caller.
    pub(crate) fn into_body(self) -> Result<ResponseBody, HttpError> {
        match self.file {
            None => Ok(ResponseBody::Memory(self.memory)),
            Some(file) => {
                let path = file
                    .into_temp_path()
                    .keep()
                    .map_err(|e| HttpError::Io(e.error))?;
                Ok(ResponseBody::File(path))
            }
        }
    }

    /// Reads the buffered bytes from the start, leaving them in place (`into_body` still
    /// returns them).
    pub(crate) fn reader(&mut self) -> io::Result<SpillReader<'_>> {
        match &mut self.file {
            None => Ok(SpillReader::Memory(Cursor::new(self.memory.as_slice()))),
            Some(file) => {
                file.seek(SeekFrom::Start(0))?;
                Ok(SpillReader::File(file))
            }
        }
    }
}

impl Write for SpillWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.file.is_none() && self.len + buf.len() as u64 > self.limit {
            let mut file = tempfile::Builder::new().prefix("sendrook-").tempfile()?;
            file.write_all(&self.memory)?;
            self.memory = Vec::new();
            self.file = Some(file);
        }
        match &mut self.file {
            Some(file) => file.write_all(buf)?,
            None => self.memory.extend_from_slice(buf),
        }
        self.len += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        match &mut self.file {
            Some(file) => file.flush(),
            None => Ok(()),
        }
    }
}

impl crate::h1::Sink for SpillWriter {
    async fn put(&mut self, bytes: &[u8]) -> Result<(), HttpError> {
        Ok(self.write_all(bytes)?)
    }
}

pub(crate) enum SpillReader<'a> {
    Memory(Cursor<&'a [u8]>),
    File(&'a mut NamedTempFile),
}

impl Read for SpillReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Memory(cursor) => cursor.read(buf),
            Self::File(file) => file.read(buf),
        }
    }
}
