//! Package and calendar serialization APIs, enabled by the `packer` feature.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use nineto5_lang::Package;

use crate::{
    compile_packer_with_setup, compile_path_with_source_options, loader, Compiler, SyscallMapping,
};

/// Compile sources at `input_path` and serialize the fixed U14 calendar image
/// followed by postcard source-map metadata (`.9t5c` / PNG `9to5` payload).
#[cfg(feature = "packer")]
pub fn pack_path(input_path: impl AsRef<Path>) -> Result<Vec<u8>> {
    pack_path_with_home(input_path, None)
}

/// Like [`pack_path`], with an optional home for `schedules:` lookup.
#[cfg(feature = "packer")]
pub fn pack_path_with_home(input_path: impl AsRef<Path>, home: Option<&Path>) -> Result<Vec<u8>> {
    pack_path_with_options(input_path, home, true)
}

/// Like [`pack_path_with_home`], optionally including per-slot source maps.
#[cfg(feature = "packer")]
pub fn pack_path_with_options(
    input_path: impl AsRef<Path>,
    home: Option<&Path>,
    include_source_map: bool,
) -> Result<Vec<u8>> {
    pack_path_with_source_options(input_path, home, include_source_map, true)
}

/// Like [`pack_path_with_options`], also controlling full schedule source storage.
#[cfg(feature = "packer")]
pub fn pack_path_with_source_options(
    input_path: impl AsRef<Path>,
    home: Option<&Path>,
    include_source_map: bool,
    include_source: bool,
) -> Result<Vec<u8>> {
    let calendar =
        compile_path_with_source_options(input_path, home, include_source_map, include_source)?;
    ensure_selected_profile_fits(&calendar)?;
    calendar.to_bytes().context("serializing Package")
}

/// Compile sources and write a `.9t5c` bytecode calendar to `output_path`.
#[cfg(feature = "packer")]
pub fn write_9to5(input_path: impl AsRef<Path>, output_path: impl AsRef<Path>) -> Result<()> {
    write_9to5_with_home(input_path, output_path, None)
}

/// Like [`write_9to5`], with an optional home for `schedules:` lookup.
#[cfg(feature = "packer")]
pub fn write_9to5_with_home(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    home: Option<&Path>,
) -> Result<()> {
    let output_path = output_path.as_ref();
    let bytes = pack_path_with_home(input_path, home)?;
    write_bytes(output_path, &bytes)
}

/// Compile sources and write a `.9t5c` calendar, or a PNG containing the
/// calendar embedded when `as_png` is true (`png` feature). In PNG mode, an
/// existing `.9t5c` package is rendered directly without recompiling sources.
#[cfg(feature = "packer")]
pub fn write_pack(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    as_png: bool,
) -> Result<()> {
    write_pack_with_home(input_path, output_path, as_png, None)
}

/// Like [`write_pack`], with an optional home for `schedules:` lookup.
#[cfg(feature = "packer")]
pub fn write_pack_with_home(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    as_png: bool,
    home: Option<&Path>,
) -> Result<()> {
    write_pack_with_options(input_path, output_path, as_png, home, true)
}

/// Like [`write_pack_with_home`], optionally including per-slot source maps.
#[cfg(feature = "packer")]
pub fn write_pack_with_options(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    as_png: bool,
    home: Option<&Path>,
    include_source_map: bool,
) -> Result<()> {
    write_pack_with_source_options(
        input_path,
        output_path,
        as_png,
        home,
        include_source_map,
        true,
    )
}

/// Like [`write_pack_with_options`], also controlling full schedule source storage.
#[cfg(feature = "packer")]
pub fn write_pack_with_source_options(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    as_png: bool,
    home: Option<&Path>,
    include_source_map: bool,
    include_source: bool,
) -> Result<()> {
    write_pack_with_source_options_and_png_month_limit(
        input_path,
        output_path,
        as_png,
        home,
        include_source_map,
        include_source,
        false,
    )
}

/// Like [`write_pack_with_source_options`], optionally limiting PNG artwork to
/// the first month of the entry schedule.
#[cfg(feature = "packer")]
pub fn write_pack_with_source_options_and_png_month_limit(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    as_png: bool,
    home: Option<&Path>,
    include_source_map: bool,
    include_source: bool,
    png_single_month: bool,
) -> Result<()> {
    write_pack_with_source_options_and_png_month_limit_and_syscalls(
        input_path,
        output_path,
        as_png,
        home,
        include_source_map,
        include_source,
        png_single_month,
        SyscallMapping::new(),
    )
}

/// Like [`write_pack_with_source_options_and_png_month_limit`], using syscall
/// names supplied by the embedding host.
#[cfg(feature = "packer")]
pub fn write_pack_with_source_options_and_png_month_limit_and_syscalls(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    as_png: bool,
    home: Option<&Path>,
    include_source_map: bool,
    include_source: bool,
    png_single_month: bool,
    syscalls: SyscallMapping,
) -> Result<()> {
    write_pack_with_source_options_and_png_month_limit_and_setup(
        input_path,
        output_path,
        as_png,
        home,
        include_source_map,
        include_source,
        png_single_month,
        syscalls,
        |_| Ok(()),
    )
}

/// Like [`write_pack_with_source_options_and_png_month_limit_and_syscalls`],
/// with a host hook for registering schedules and compiler options.
#[cfg(feature = "packer")]
pub fn write_pack_with_source_options_and_png_month_limit_and_setup(
    input_path: impl AsRef<Path>,
    output_path: impl AsRef<Path>,
    as_png: bool,
    home: Option<&Path>,
    include_source_map: bool,
    include_source: bool,
    png_single_month: bool,
    syscalls: SyscallMapping,
    setup: impl FnOnce(&mut Compiler) -> Result<()>,
) -> Result<()> {
    let input_path = input_path.as_ref();
    let output_path = output_path.as_ref();
    if as_png {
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
                let loader = loader::from_path_with_home(input_path, home)
                    .with_context(|| format!("opening {}", input_path.display()))?;
                let calendar = compile_packer_with_setup(
                    loader,
                    include_source_map,
                    include_source,
                    syscalls.clone(),
                    setup,
                )?;
                ensure_selected_profile_fits(&calendar)?;
                calendar
            };
            let png_bytes = calendar_to_png_with_month_limit(&calendar, png_single_month)
                .with_context(|| format!("rendering calendar for {}", input_path.display()))?;
            let embedded = embed_calendar_buffer(&png_bytes, &calendar)
                .context("embedding .9t5c calendar into PNG")?;
            write_bytes(output_path, &embedded)
        }
        #[cfg(not(feature = "png"))]
        {
            let _ = (
                input_path,
                output_path,
                home,
                include_source_map,
                include_source,
                png_single_month,
                syscalls,
                setup,
            );
            anyhow::bail!("PNG pack requires the nineto5-sck `png` feature");
        }
    } else {
        let loader = loader::from_path_with_home(input_path, home)
            .with_context(|| format!("opening {}", input_path.display()))?;
        let calendar =
            compile_packer_with_setup(loader, include_source_map, include_source, syscalls, setup)?;
        ensure_selected_profile_fits(&calendar)?;
        let bytes = calendar.to_bytes().context("serializing Package")?;
        write_bytes(output_path, &bytes)
    }
}

#[cfg(feature = "packer")]
fn ensure_selected_profile_fits(package: &Package) -> Result<()> {
    if package.calendar_type != nineto5_lang::CalendarType::Vec {
        return Ok(());
    }
    let requested = package
        .source_map
        .schedules
        .get(package.source_map.entry as usize)
        .and_then(|schedule| schedule.header.calendar_type);
    if requested == Some(nineto5_lang::CalendarType::Vec) {
        return Ok(());
    }
    let target = requested.unwrap_or(nineto5_lang::CalendarType::Calendar32k);
    crate::cli::print_calendar_metadata_with_limits(
        package,
        crate::cli::CalendarLimits::for_type(target),
    );
    println!();
    let reason = if requested.is_some() {
        format!(
            "selected calendar type {} cannot fit this image",
            target.name()
        )
    } else {
        format!(
            "no fixed calendar profile can fit this image (largest profile checked: {})",
            target.name()
        )
    };
    anyhow::bail!("{reason}; memory usage is shown above")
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
