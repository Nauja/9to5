//! HTTP(S) `.9t5c` / packaged PNG → [`Calendar16k`].

use std::io::Read;

use nineto5_lang::Package;

use crate::unpacker::decode::{calendar_from_bytes, PackageKind};
use crate::unpacker::error::UnpackError;
use crate::unpacker::Unpacker;

/// Unpacker whose package is fetched from an `http(s)` URL.
#[derive(Debug, Clone)]
pub struct UrlUnpacker {
    url: String,
    kind: PackageKind,
}

impl UrlUnpacker {
    /// Open an `http://` or `https://` URL ending in `.9t5c` or `.png`.
    pub fn from_url(url: impl AsRef<str>) -> Result<Self, UnpackError> {
        let url = url.as_ref().trim().to_string();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(UnpackError::UnsupportedUrl(url));
        }
        let path_part = url.split(['?', '#']).next().unwrap_or(url.as_str());
        let Some(kind) = PackageKind::from_path_part(path_part) else {
            return Err(UnpackError::UnsupportedUrl(url));
        };
        Ok(Self { url, kind })
    }

    /// Absolute package URL.
    pub fn url(&self) -> &str {
        &self.url
    }
}

impl Unpacker for UrlUnpacker {
    fn unpack(&mut self) -> Result<Package, UnpackError> {
        let bytes = fetch_bytes(&self.url)?;
        calendar_from_bytes(self.kind, &self.url, &bytes)
    }
}

fn fetch_bytes(url: &str) -> Result<Vec<u8>, UnpackError> {
    let response = ureq::get(url).call().map_err(|error| UnpackError::Http {
        url: url.to_string(),
        message: error.to_string(),
    })?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut bytes)
        .map_err(|error| UnpackError::Http {
            url: url.to_string(),
            message: error.to_string(),
        })?;
    Ok(bytes)
}
