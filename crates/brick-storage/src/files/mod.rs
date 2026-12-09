mod error;
mod format;

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use brick_command::JobContext;

pub use error::FileStoreError;
pub use format::{FILE_FORMAT_VERSION, FileKey, FileReader};

const SEALED_EXTENSION: &str = "brkf";
const PARTIAL_EXTENSION: &str = "part";
const MAX_NAME_LEN: usize = 64;
const COPY_BUFFER: usize = 64 * 1024;
pub const DEFAULT_FILE_SIZE_LIMIT: u64 = 2 << 30;

#[derive(Debug)]
pub struct FileSeal {
    pub key: FileKey,
    pub size: u64,
    pub ciphertext_sha256: String,
}

#[derive(Debug, Clone)]
pub struct FileStore {
    root: PathBuf,
    size_limit: u64,
}

impl FileStore {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, FileStoreError> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        Ok(Self {
            root,
            size_limit: DEFAULT_FILE_SIZE_LIMIT,
        })
    }

    pub fn with_size_limit(mut self, size_limit: u64) -> Self {
        self.size_limit = size_limit;
        self
    }

    pub fn write(
        &self,
        name: &str,
        mut source: impl Read,
        total: Option<u64>,
        job: &JobContext,
    ) -> Result<FileSeal, FileStoreError> {
        let target = self.sealed_path(name)?;
        if target.try_exists()? {
            return Err(FileStoreError::AlreadyExists);
        }
        let key = FileKey::generate()?;
        let partial = self.partial_path(name)?;
        let result = self
            .write_partial(&partial, &key, &mut source, total, job)
            .and_then(|sealed| {
                publish(&partial, &target)?;
                Ok(sealed)
            });
        let _ = fs::remove_file(&partial);
        let sealed = result?;
        Ok(FileSeal {
            key,
            size: sealed.size,
            ciphertext_sha256: sealed.ciphertext_sha256,
        })
    }

    pub fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<FileSeal, FileStoreError> {
        self.write(name, bytes, Some(bytes.len() as u64), &JobContext::silent())
    }

    pub fn reader(&self, name: &str, key: &FileKey) -> Result<FileReader<BufReader<File>>, FileStoreError> {
        let file = File::open(self.sealed_path(name)?)?;
        FileReader::new(BufReader::new(file), key)
    }

    pub fn read_to_vec(&self, name: &str, key: &FileKey) -> Result<Vec<u8>, FileStoreError> {
        let mut plain = Vec::new();
        self.reader(name, key)?
            .take(self.size_limit.saturating_add(1))
            .read_to_end(&mut plain)?;
        if plain.len() as u64 > self.size_limit {
            return Err(FileStoreError::TooLarge { limit: self.size_limit });
        }
        Ok(plain)
    }

    pub fn decrypt_to(
        &self,
        name: &str,
        key: &FileKey,
        mut sink: impl Write,
        job: &JobContext,
    ) -> Result<u64, FileStoreError> {
        let total = self.plaintext_len(name)?;
        let mut reader = self.reader(name, key)?;
        let mut buffer = zeroize::Zeroizing::new(vec![0u8; COPY_BUFFER]);
        let mut done = 0u64;
        loop {
            if !job.step(done, total) {
                return Err(FileStoreError::Cancelled);
            }
            let count = reader.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            sink.write_all(buffer.get(..count).unwrap_or_default())?;
            done = done.saturating_add(count as u64);
        }
        sink.flush()?;
        job.step(done, Some(done));
        Ok(done)
    }

    pub fn contains(&self, name: &str) -> Result<bool, FileStoreError> {
        Ok(self.sealed_path(name)?.try_exists()?)
    }

    pub fn remove(&self, name: &str) -> Result<bool, FileStoreError> {
        match fs::remove_file(self.sealed_path(name)?) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    pub fn remove_partials(&self) -> Result<usize, FileStoreError> {
        let mut removed = 0;
        for entry in fs::read_dir(&self.root)? {
            let path = entry?.path();
            if path.extension().is_some_and(|extension| extension == PARTIAL_EXTENSION) {
                fs::remove_file(&path)?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    fn write_partial(
        &self,
        partial: &Path,
        key: &FileKey,
        source: &mut impl Read,
        total: Option<u64>,
        job: &JobContext,
    ) -> Result<format::Sealed, FileStoreError> {
        let file = File::create_new(partial)?;
        let mut sink = BufWriter::new(file);
        if !job.step(0, total) {
            return Err(FileStoreError::Cancelled);
        }
        let sealed = format::seal(key, source, &mut sink, self.size_limit, |done| job.step(done, total))?;
        let file = sink
            .into_inner()
            .map_err(|error| FileStoreError::from(error.into_error()))?;
        file.sync_all()?;
        Ok(sealed)
    }

    fn plaintext_len(&self, name: &str) -> Result<Option<u64>, FileStoreError> {
        let length = fs::metadata(self.sealed_path(name)?)?.len();
        Ok(format::plaintext_len(length))
    }

    fn sealed_path(&self, name: &str) -> Result<PathBuf, FileStoreError> {
        check_name(name)?;
        Ok(self.root.join(format!("{name}.{SEALED_EXTENSION}")))
    }

    fn partial_path(&self, name: &str) -> Result<PathBuf, FileStoreError> {
        check_name(name)?;
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).map_err(|_| FileStoreError::Randomness)?;
        Ok(self
            .root
            .join(format!("{name}.{}.{PARTIAL_EXTENSION}", hex::encode(nonce))))
    }
}

fn publish(partial: &Path, target: &Path) -> Result<(), FileStoreError> {
    match fs::hard_link(partial, target) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Err(FileStoreError::AlreadyExists),
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            if target.try_exists()? {
                return Err(FileStoreError::AlreadyExists);
            }
            Ok(fs::rename(partial, target)?)
        }
        Err(error) => Err(error.into()),
    }
}

fn check_name(name: &str) -> Result<(), FileStoreError> {
    let valid = (1..=MAX_NAME_LEN).contains(&name.len())
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    if valid {
        Ok(())
    } else {
        Err(FileStoreError::InvalidName)
    }
}
