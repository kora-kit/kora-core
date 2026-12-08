use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

pub const EXPORT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ExportError {
    #[error("this export uses schema {found}, written by {writer}; this app reads up to schema {supported}")]
    TooNew { found: u32, supported: u32, writer: String },
    #[error("`{field}` is not a finite number and cannot be exported")]
    NonFinite { field: String },
    #[error("the export is malformed: {0}")]
    Malformed(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportEnvelope {
    pub schema_version: u32,
    pub writer: String,
    pub kind: String,
    pub payload: Value,
}

#[derive(Deserialize)]
struct Header {
    schema_version: u32,
    #[serde(default)]
    writer: String,
}

impl ExportEnvelope {
    pub fn new(kind: impl Into<String>, payload: Value) -> Self {
        Self {
            schema_version: EXPORT_SCHEMA_VERSION,
            writer: concat!("brick-engine ", env!("CARGO_PKG_VERSION")).to_owned(),
            kind: kind.into(),
            payload,
        }
    }

    pub fn to_json(&self) -> Result<String, ExportError> {
        serde_json::to_string_pretty(self).map_err(|error| ExportError::Malformed(error.to_string()))
    }

    pub fn from_json(text: &str) -> Result<Self, ExportError> {
        let header: Header = serde_json::from_str(text).map_err(|error| ExportError::Malformed(error.to_string()))?;
        if header.schema_version > EXPORT_SCHEMA_VERSION {
            return Err(ExportError::TooNew {
                found: header.schema_version,
                supported: EXPORT_SCHEMA_VERSION,
                writer: header.writer,
            });
        }
        serde_json::from_str(text).map_err(|error| ExportError::Malformed(error.to_string()))
    }
}

pub fn finite_number(field: &str, value: f64) -> Result<Value, ExportError> {
    serde_json::Number::from_f64(value)
        .map(Value::Number)
        .ok_or_else(|| ExportError::NonFinite {
            field: field.to_owned(),
        })
}
