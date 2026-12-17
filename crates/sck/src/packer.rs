//! Package and calendar serialization APIs, enabled by the `packer` feature.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use nineto5_lang::Package;

use crate::{
    compile_packer_with_setup, compile_path_with_source_options_and_syscalls, loader, Compiler,
    SyscallMapping,
};

/// Options shared by package serialization and PNG output.
#[derive(Debug, Clone, derive_builder::Builder)]
#[builder(pattern = "owned", default)]
pub struct PackOptions {
    /// Home directory used to resolve `schedules:` dependencies.
    #[builder(default, setter(strip_option))]
    pub home_dir: Option<PathBuf>,
    /// Include per-instruction source locations in the package.
    #[builder(default = "true")]
    pub include_source_map: bool,
    /// Include the full source text in the package.
    #[builder(default = "true")]
    pub include_source: bool,
    /// Embed the compiled package in a PNG instead of writing `.9t5c` bytes.
    #[builder(default)]
    pub as_png: bool,
    /// Limit generated PNG artwork to the first month of the entry schedule.
    #[builder(default)]
    pub png_single_month: bool,
    /// Host-defined source syscall names and IDs.
    #[builder(default)]
    pub syscalls: SyscallMapping,
}

impl Default for PackOptions {
    fn default() -> Self {
        Self {
            home_dir: None,
            include_source_map: true,
            include_source: true,
            as_png: false,
            png_single_month: false,
            syscalls: SyscallMapping::new(),
        }
    }
}

impl PackOptions {
    /// Start configuring pack options with their defaults.
    pub fn builder() -> PackOptionsBuilder {
        PackOptionsBuilder::default()
    }
}

/// Compile sources at `input_path` and serialize the fixed U14 calendar image
/// followed by postcard source-map metadata (`.9t5c` / PNG `9to5` payload).
#[cfg(feature = "packer")]
pub fn pack_path(input_path: impl AsRef<Path>) -> Result<Vec<u8>> {
    pack_path_with_options(input_path, &PackOptions::default())
}

/// Compile sources at `input_path` using `options` and serialize the package.
#[cfg(feature = "packer")]
pub fn pack_path_with_options(
    input_path: impl AsRef<Path>,
    options: &PackOptions,
) -> Result<Vec<u8>> {
    let calendar = compile_path_with_source_options_and_syscalls(
        input_path,
        options.home_dir.as_deref(),
        options.include_source_map,
        options.include_source,
        options.syscalls.clone(),
    )?;
    ensure_selected_profile_fits(&calendar)?;
    calendar.to_bytes().context("serializing Package")
}

/// Compile sources and write a `.9t5c` bytecode calendar to `output_path`.
#[cfg(feature = "packer")]
pub fn write_9to5(input_path: impl AsRef<Path>, output_path: impl AsRef<Path>) -> Result<()> {
    write_9to5_with_options(input_path, output_path, &PackOptions::default())
}

/// Compile sources and write a `.9t5c` package using `options`.
#[cfg(feature = "packer")]
pub fn write_9to5_with_options(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    options: &PackOptions,
) -> Result<()> {
    let output_path = output_path.as_ref();
    let bytes = pack_path_with_options(input_path, options)?;
    write_bytes(output_path, &bytes)
}

/// Compile sources and write a `.9t5c` calendar or PNG using `options`.
///
/// In PNG mode, an existing `.9t5c` package is rendered directly without
/// recompiling sources.
#[cfg(feature = "packer")]
pub fn write_pack(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    options: &PackOptions,
) -> Result<()> {
    write_pack_with_setup(input_path, output_path, options, |_| Ok(()))
}

/// Like [`write_pack`], allowing the host to configure the compiler before
/// compilation (for example, by registering custom record types).
#[cfg(feature = "packer")]
pub fn write_pack_with_setup(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    options: &PackOptions,
    setup: impl FnOnce(&mut Compiler) -> Result<()>,
) -> Result<()> {
    let input_path = input_path.as_ref();
    let output_path = output_path.as_ref();
    if options.as_png {
        #[cfg(feature = "png")]
        {
            use nineto5_png::{calendar_to_png_with_month_limit, embed_calendar_buffer};

            let calendar = if input_path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("9t5c"))
            {
                let path = input_path.to_str().with_context(|| {
                    format!("path is not valid UTF-8: {}", input_path.display())
                })?;
                crate::unpack_path(path)
                    .with_context(|| format!("loading {}", input_path.display()))?
            } else {
                let loader = loader::from_path_with_home(input_path, options.home_dir.as_deref())
                    .with_context(|| format!("opening {}", input_path.display()))?;
                let calendar = compile_packer_with_setup(
                    loader,
                    options.include_source_map,
                    options.include_source,
                    options.syscalls.clone(),
                    setup,
                )?;
                ensure_selected_profile_fits(&calendar)?;
                calendar
            };
            let png_bytes =
                calendar_to_png_with_month_limit(&calendar, options.png_single_month)
                    .with_context(|| format!("rendering calendar for {}", input_path.display()))?;
            let embedded = embed_calendar_buffer(&png_bytes, &calendar)
                .context("embedding .9t5c calendar into PNG")?;
            write_bytes(output_path, &embedded)
        }
        #[cfg(not(feature = "png"))]
        {
            let _ = (input_path, output_path, options, setup);
            anyhow::bail!("PNG pack requires the nineto5-sck `png` feature");
        }
    } else {
        let loader = loader::from_path_with_home(input_path, options.home_dir.as_deref())
            .with_context(|| format!("opening {}", input_path.display()))?;
        let calendar = compile_packer_with_setup(
            loader,
            options.include_source_map,
            options.include_source,
            options.syscalls.clone(),
            setup,
        )?;
        ensure_selected_profile_fits(&calendar)?;
        let bytes = calendar.to_bytes().context("serializing Package")?;
        write_bytes(output_path, &bytes)
    }
}

#[cfg(feature = "packer")]
fn ensure_selected_profile_fits(package: &Package) -> Result<()> {
    if package.calendar_type != nineto5_lang::MemoryType::Vec {
        return Ok(());
    }
    let requested = package
        .source_map
        .schedules
        .get(usize::try_from(package.source_map.entry).unwrap_or(usize::MAX))
        .and_then(|schedule| schedule.header.calendar_type);
    if requested == Some(nineto5_lang::MemoryType::Vec) {
        return Ok(());
    }
    let reason = if let Some(target) = requested {
        format!(
            "selected calendar type {} cannot fit this image",
            target.name()
        )
    } else {
        format!(
            "no fixed calendar profile can fit this image (largest profile checked: {})",
            nineto5_lang::MemoryType::Calendar32k.name()
        )
    };
    anyhow::bail!("{reason}")
}

#[cfg(feature = "packer")]
fn write_bytes(output_path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
    }
    fs::write(output_path, bytes).with_context(|| format!("writing {}", output_path.display()))?;
    Ok(())
}
