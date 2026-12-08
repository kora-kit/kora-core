use std::io::{Read, Write};

use chacha20poly1305::{AeadInOut, Key, KeyInit, Tag, XChaCha20Poly1305, XNonce};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::FileStoreError;

pub const FILE_FORMAT_VERSION: u8 = 1;

const MAGIC: [u8; 4] = *b"BRKF";
const CHUNK_LEN: u32 = 64 * 1024;
const MIN_CHUNK_LEN: u32 = 1024;
const MAX_CHUNK_LEN: u32 = 1 << 20;
const TAG_LEN: usize = 16;
const PREFIX_LEN: usize = 19;
pub(crate) const HEADER_LEN: usize = MAGIC.len() + 1 + 4 + PREFIX_LEN;

pub struct FileKey(Zeroizing<[u8; 32]>);

impl FileKey {
    pub fn generate() -> Result<Self, FileStoreError> {
        let mut bytes = Zeroizing::new([0u8; 32]);
        getrandom::fill(bytes.as_mut()).map_err(|_| FileStoreError::Randomness)?;
        Ok(Self(bytes))
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, FileStoreError> {
        let array: [u8; 32] = bytes.try_into().map_err(|_| FileStoreError::InvalidKey)?;
        Ok(Self(Zeroizing::new(array)))
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new(&Key::from(*self.0))
    }
}

impl std::fmt::Debug for FileKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FileKey(..)")
    }
}

struct Header {
    chunk_len: u32,
    prefix: [u8; PREFIX_LEN],
}

impl Header {
    fn fresh() -> Result<Self, FileStoreError> {
        let mut prefix = [0u8; PREFIX_LEN];
        getrandom::fill(&mut prefix).map_err(|_| FileStoreError::Randomness)?;
        Ok(Self {
            chunk_len: CHUNK_LEN,
            prefix,
        })
    }

    fn encode(&self) -> [u8; HEADER_LEN] {
        let mut bytes = [0u8; HEADER_LEN];
        let (magic, rest) = bytes.split_at_mut(MAGIC.len());
        magic.copy_from_slice(&MAGIC);
        let (version, rest) = rest.split_at_mut(1);
        version.copy_from_slice(&[FILE_FORMAT_VERSION]);
        let (chunk, prefix) = rest.split_at_mut(4);
        chunk.copy_from_slice(&self.chunk_len.to_le_bytes());
        prefix.copy_from_slice(&self.prefix);
        bytes
    }

    fn decode(bytes: &[u8; HEADER_LEN]) -> Result<Self, FileStoreError> {
        let (magic, rest) = bytes.split_at(MAGIC.len());
        let (version, rest) = rest.split_at(1);
        let (chunk, prefix) = rest.split_at(4);
        if magic != MAGIC {
            return Err(FileStoreError::Corrupt);
        }
        match version.first().copied() {
            Some(FILE_FORMAT_VERSION) => {}
            Some(found) if found > FILE_FORMAT_VERSION => {
                return Err(FileStoreError::TooNew {
                    found,
                    supported: FILE_FORMAT_VERSION,
                });
            }
            _ => return Err(FileStoreError::Corrupt),
        }
        let chunk_len = u32::from_le_bytes(chunk.try_into().map_err(|_| FileStoreError::Corrupt)?);
        if !(MIN_CHUNK_LEN..=MAX_CHUNK_LEN).contains(&chunk_len) {
            return Err(FileStoreError::Corrupt);
        }
        Ok(Self {
            chunk_len,
            prefix: prefix.try_into().map_err(|_| FileStoreError::Corrupt)?,
        })
    }

    fn nonce(&self, counter: u32, last: bool) -> XNonce {
        let mut nonce = [0u8; 24];
        let (prefix, rest) = nonce.split_at_mut(PREFIX_LEN);
        prefix.copy_from_slice(&self.prefix);
        let (count, flag) = rest.split_at_mut(4);
        count.copy_from_slice(&counter.to_be_bytes());
        flag.copy_from_slice(&[u8::from(last)]);
        XNonce::from(nonce)
    }

    fn sealed_chunk_len(&self) -> usize {
        self.chunk_len as usize + TAG_LEN
    }
}

fn read_up_to(source: &mut impl Read, len: usize, into: &mut Vec<u8>) -> Result<(), FileStoreError> {
    let wanted = len.saturating_sub(into.len()) as u64;
    source.by_ref().take(wanted).read_to_end(into)?;
    Ok(())
}

pub(crate) struct Sealed {
    pub size: u64,
    pub ciphertext_sha256: String,
}

pub(crate) fn seal(
    key: &FileKey,
    source: &mut impl Read,
    sink: &mut impl Write,
    limit: u64,
    mut keep_going: impl FnMut(u64) -> bool,
) -> Result<Sealed, FileStoreError> {
    let header = Header::fresh()?;
    let header_bytes = header.encode();
    let cipher = key.cipher();
    let mut hasher = Sha256::new();
    sink.write_all(&header_bytes)?;
    hasher.update(header_bytes);
    let chunk_len = header.chunk_len as usize;
    let mut current = Zeroizing::new(Vec::with_capacity(chunk_len));
    read_up_to(source, chunk_len, &mut current)?;
    let mut size = 0u64;
    let mut counter = 0u32;
    loop {
        let mut next = Zeroizing::new(Vec::with_capacity(chunk_len));
        read_up_to(source, chunk_len, &mut next)?;
        let last = next.is_empty();
        size = size.saturating_add(current.len() as u64);
        if size > limit {
            return Err(FileStoreError::TooLarge { limit });
        }
        let tag = cipher
            .encrypt_inout_detached(
                &header.nonce(counter, last),
                &header_bytes,
                current.as_mut_slice().into(),
            )
            .map_err(|_| FileStoreError::TooLarge { limit })?;
        sink.write_all(&current)?;
        sink.write_all(&tag)?;
        hasher.update(current.as_slice());
        hasher.update(tag);
        if !keep_going(size) {
            return Err(FileStoreError::Cancelled);
        }
        if last {
            break;
        }
        counter = counter.checked_add(1).ok_or(FileStoreError::TooLarge { limit })?;
        current = next;
    }
    sink.flush()?;
    Ok(Sealed {
        size,
        ciphertext_sha256: hex::encode(hasher.finalize()),
    })
}

pub(crate) fn plaintext_len(ciphertext_len: u64) -> Option<u64> {
    let body = ciphertext_len.checked_sub(HEADER_LEN as u64)?;
    let sealed = u64::from(CHUNK_LEN) + TAG_LEN as u64;
    let chunks = body.div_ceil(sealed).max(1);
    body.checked_sub(chunks * TAG_LEN as u64)
}

pub struct FileReader<R: Read> {
    inner: R,
    cipher: XChaCha20Poly1305,
    header: Header,
    header_bytes: [u8; HEADER_LEN],
    counter: u32,
    lookahead: Option<u8>,
    plain: Zeroizing<Vec<u8>>,
    position: usize,
    finished: bool,
}

impl<R: Read> FileReader<R> {
    pub fn new(mut inner: R, key: &FileKey) -> Result<Self, FileStoreError> {
        let mut header_bytes = [0u8; HEADER_LEN];
        inner
            .read_exact(&mut header_bytes)
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::UnexpectedEof => FileStoreError::Corrupt,
                _ => FileStoreError::from(error),
            })?;
        let header = Header::decode(&header_bytes)?;
        Ok(Self {
            inner,
            cipher: key.cipher(),
            header,
            header_bytes,
            counter: 0,
            lookahead: None,
            plain: Zeroizing::new(Vec::new()),
            position: 0,
            finished: false,
        })
    }

    fn open_next_chunk(&mut self) -> Result<(), FileStoreError> {
        let wanted = self.header.sealed_chunk_len();
        let mut sealed = Zeroizing::new(Vec::with_capacity(wanted));
        sealed.extend(self.lookahead.take());
        read_up_to(&mut self.inner, wanted, &mut sealed)?;
        let last = sealed.len() < wanted || {
            let mut one = Vec::with_capacity(1);
            read_up_to(&mut self.inner, 1, &mut one)?;
            self.lookahead = one.first().copied();
            self.lookahead.is_none()
        };
        let body_len = sealed.len().checked_sub(TAG_LEN).ok_or(FileStoreError::Corrupt)?;
        let (body, tag) = sealed.split_at_mut(body_len);
        let tag = Tag::try_from(&*tag).map_err(|_| FileStoreError::Corrupt)?;
        self.cipher
            .decrypt_inout_detached(
                &self.header.nonce(self.counter, last),
                &self.header_bytes,
                (&mut *body).into(),
                &tag,
            )
            .map_err(|_| FileStoreError::Corrupt)?;
        sealed.truncate(body_len);
        self.plain = sealed;
        self.position = 0;
        self.finished = last;
        if !last {
            self.counter = self.counter.checked_add(1).ok_or(FileStoreError::Corrupt)?;
        }
        Ok(())
    }
}

impl<R: Read> Read for FileReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        while self.position >= self.plain.len() {
            if self.finished {
                return Ok(0);
            }
            self.open_next_chunk()?;
        }
        let available = self.plain.get(self.position..).unwrap_or_default();
        let count = available.len().min(buf.len());
        let (target, _) = buf.split_at_mut(count);
        let (source, _) = available.split_at(count);
        target.copy_from_slice(source);
        self.position += count;
        Ok(count)
    }
}
