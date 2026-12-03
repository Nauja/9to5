//! Shared `.9t5c` / PNG package → [`Calendar32k`] decode.

use nineto5_lang::Package;

use crate::unpacker::error::UnpackError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackageKind {
    NineTo5,
    Png,
}

impl PackageKind {
    pub(crate) fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "9t5c" => Some(Self::NineTo5),
            "png" => Some(Self::Png),
            _ => None,
        }
    }

    /// Extension (or URL path) without query/fragment, case-insensitive.
    #[cfg(feature = "net")]
    pub(crate) fn from_path_part(path_part: &str) -> Option<Self> {
        let lower = path_part.to_ascii_lowercase();
        if lower.ends_with(".9t5c") {
            Some(Self::NineTo5)
        } else if lower.ends_with(".png") {
            Some(Self::Png)
        } else {
            None
        }
    }
}

pub(crate) fn calendar_from_bytes(
    kind: PackageKind,
    label: &str,
    bytes: &[u8],
) -> Result<Package, UnpackError> {
    match kind {
        PackageKind::NineTo5 => Package::from_bytes(bytes)
            .map_err(|error| UnpackError::Deserialize(format!("deserializing {label}: {error}"))),
        PackageKind::Png => {
            #[cfg(feature = "png")]
            {
                nineto5_png::load_calendar_buffer(bytes).map_err(|error| match error {
                    nineto5_png::error::LoadError::NoEmbeddedCalendar => {
                        UnpackError::NoEmbeddedPackage(format!(
                            "{label}: PNG has no embedded .9t5c Calendar32k"
                        ))
                    }
                    other => UnpackError::Deserialize(format!(
                        "reading embedded .9t5c Calendar32k from {label}: {other}"
                    )),
                })
            }
            #[cfg(not(feature = "png"))]
            {
                let _ = (label, bytes);
                Err(UnpackError::PngFeatureDisabled)
            }
        }
    }
}
