//! Local `.9t5c` / packaged PNG → [`Calendar32k`].

use std::fs;
use std::path::{Path, PathBuf};

use nineto5_lang::Package;

use crate::unpacker::decode::{calendar_from_bytes, PackageKind};
use crate::unpacker::error::UnpackError;
use crate::unpacker::Unpacker;

/// Unpacker for a local `.9t5c` package or PNG with an embedded package.
#[derive(Debug, Clone)]
pub struct PathUnpacker {
    path: PathBuf,
    kind: PackageKind,
}

impl PathUnpacker {
    /// Open a local `.9t5c` or `.png` package path.
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, UnpackError> {
        let path = path.as_ref();
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default();
        let Some(kind) = PackageKind::from_extension(extension) else {
            return Err(UnpackError::UnsupportedPath(PathBuf::from(path)));
        };
        if !path.is_file() {
            return Err(UnpackError::Io {
                context: format!("opening {}", path.display()),
                source: std::io::Error::new(std::io::ErrorKind::NotFound, "package file not found"),
            });
        }
        Ok(Self {
            path: path.to_path_buf(),
            kind,
        })
    }

    /// Local package path.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Unpacker for PathUnpacker {
    fn unpack(&mut self) -> Result<Package, UnpackError> {
        let label = self.path.display().to_string();
        match self.kind {
            PackageKind::NineTo5 => {
                let bytes = fs::read(&self.path).map_err(|source| UnpackError::Io {
                    context: format!("reading {label}"),
                    source,
                })?;
                calendar_from_bytes(PackageKind::NineTo5, &label, &bytes)
            }
            PackageKind::Png => {
                #[cfg(feature = "png")]
                {
                    nineto5_png::load_calendar_path(&self.path).map_err(|error| match error {
                        nineto5_png::error::LoadError::NoEmbeddedCalendar => {
                            UnpackError::NoEmbeddedPackage(format!(
                                "{label}: PNG has no embedded .9t5c Calendar32k"
                            ))
                        }
                        nineto5_png::error::LoadError::Io(source) => UnpackError::Io {
                            context: format!("reading {label}"),
                            source,
                        },
                        other => UnpackError::Deserialize(format!(
                            "reading embedded .9t5c Calendar32k from {label}: {other}"
                        )),
                    })
                }
                #[cfg(not(feature = "png"))]
                {
                    Err(UnpackError::PngFeatureDisabled)
                }
            }
        }
    }
}
