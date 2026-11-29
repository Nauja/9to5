//! Extract a [`Package`] from a local `.9t5c` / PNG or URL.
//!
//! [`PathUnpacker`] reads local packages; [`UrlUnpacker`] (`net` feature)
//! fetches remote `.9t5c` / `.png`. [`from_path`] picks the right unpacker;
//! [`unpack_path`] returns the calendar directly.

mod decode;
mod error;
mod path;
#[cfg(feature = "net")]
mod url;

pub use error::UnpackError;
pub use path::PathUnpacker;
#[cfg(feature = "net")]
pub use url::UrlUnpacker;

use nineto5_lang::Package;

/// Extract a serialized [`Package`] (`.9t5c` or PNG with `9to5`).
pub trait Unpacker {
    /// Deserialize the package.
    fn unpack(&mut self) -> Result<Package, UnpackError>;
}

impl Unpacker for Box<dyn Unpacker> {
    fn unpack(&mut self) -> Result<Package, UnpackError> {
        (**self).unpack()
    }
}

fn is_url(input: &str) -> bool {
    let t = input.trim();
    t.starts_with("http://") || t.starts_with("https://")
}

/// Open a package unpacker from a local path or `http(s)` URL.
///
/// - `http://` / `https://` … `.9t5c` / `.png` → [`UrlUnpacker`] (`net`)
/// - local `.9t5c` / `.png` → [`PathUnpacker`]
pub fn from_path(path: impl AsRef<str>) -> Result<Box<dyn Unpacker>, UnpackError> {
    let path = path.as_ref().trim();
    if is_url(path) {
        #[cfg(feature = "net")]
        {
            return Ok(Box::new(UrlUnpacker::from_url(path)?));
        }
        #[cfg(not(feature = "net"))]
        {
            let _ = path;
            return Err(UnpackError::NetFeatureDisabled);
        }
    }
    match PathUnpacker::from_path(path) {
        Ok(unpacker) => Ok(Box::new(unpacker)),
        Err(error) => Err(error),
    }
}

/// Extract a [`Package`] from a local `.9t5c` / PNG package or URL.
///
/// Same as [`from_path`] followed by [`Unpacker::unpack`].
pub fn unpack_path(path: impl AsRef<str>) -> Result<Package, UnpackError> {
    from_path(path)?.unpack()
}
