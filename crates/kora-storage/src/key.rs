use zeroize::Zeroizing;

use crate::StorageError;

pub struct StorageKey(Zeroizing<[u8; 32]>);

impl StorageKey {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, StorageError> {
        let array: [u8; 32] = bytes.try_into().map_err(|_| StorageError::InvalidKey)?;
        Ok(Self(Zeroizing::new(array)))
    }

    pub fn from_hex(text: &str) -> Result<Self, StorageError> {
        let bytes = Zeroizing::new(hex::decode(text.trim()).map_err(|_| StorageError::InvalidKey)?);
        Self::from_bytes(&bytes)
    }

    pub(crate) fn pragma(&self) -> Zeroizing<String> {
        Zeroizing::new(format!("PRAGMA key = \"x'{}'\";", hex::encode(*self.0)))
    }
}

impl std::fmt::Debug for StorageKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StorageKey(..)")
    }
}
