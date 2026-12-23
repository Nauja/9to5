use std::{env, fs, path::Path, path::PathBuf};

fn watch_schedule_sources(directory: &Path) {
    println!("cargo:rerun-if-changed={}", directory.display());
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            watch_schedule_sources(&path);
        } else if path.extension().is_some_and(|extension| extension == "9t5") {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
}

fn embedded_calendar(out_dir: &Path) {
    const ENV: &str = "NINETO5_PICO2_EMBEDDED_CALENDAR";
    println!("cargo:rerun-if-env-changed={ENV}");
    println!("cargo:rerun-if-env-changed=NINETO5_HOME");
    let path = env::var_os(ENV).unwrap_or_else(|| {
        panic!("feature `embedded-calendar` requires {ENV} to point to a .9t5 or .9t5c calendar")
    });
    let path = PathBuf::from(path);
    println!("cargo:rerun-if-changed={}", path.display());

    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let package = match extension.as_str() {
        "9t5" => {
            if let Some(home) = env::var_os("NINETO5_HOME") {
                watch_schedule_sources(&PathBuf::from(home).join("schedules"));
            }
            let options = nineto5_sck::CompileOptions {
                include_source_map: false,
                include_source: false,
                ..nineto5_host::compiler::compile_options()
            };
            nineto5_sck::compile_path_with_setup(&path, &options, |compiler| {
                nineto5_host::compiler::configure_compiler(compiler)?;
                Ok(())
            })
            .unwrap_or_else(|error| {
                panic!(
                    "failed to compile embedded schedule {}: {error:#}",
                    path.display()
                )
            })
        }
        "9t5c" => nineto5_sck::load_path(&path).unwrap_or_else(|error| {
            panic!(
                "failed to load embedded calendar {}: {error:#}",
                path.display()
            )
        }),
        _ => panic!(
            "{ENV} must point to a `.9t5` schedule or `.9t5c` package, got {}",
            path.display()
        ),
    };
    let profile_cfg = match package.calendar_type() {
        nineto5_sck::MemoryType::Calendar4k => "pico_calendar_2k",
        nineto5_sck::MemoryType::Calendar32k => "pico_calendar_16k",
        nineto5_sck::MemoryType::Calendar16k => "pico_calendar_8k",
        nineto5_sck::MemoryType::Calendar8k => "pico_calendar_4k",
        nineto5_sck::MemoryType::CalendarRam16k => "pico_calendar_ram8k",
        nineto5_sck::MemoryType::CalendarRam32k => "pico_calendar_ram16k",
        nineto5_sck::MemoryType::CalendarRam8k => "pico_calendar_ram4k",
        nineto5_sck::MemoryType::CalendarRam4k => "pico_calendar_ram2k",
        nineto5_sck::MemoryType::Calendar256 => "pico_calendar_128",
        nineto5_sck::MemoryType::Calendar512 => "pico_calendar_256",
        nineto5_sck::MemoryType::Calendar1k => "pico_calendar_512",
        nineto5_sck::MemoryType::Calendar2k => "pico_calendar_1k",
        nineto5_sck::MemoryType::CalendarRam256 => "pico_calendar_ram128",
        nineto5_sck::MemoryType::CalendarRam512 => "pico_calendar_ram256",
        nineto5_sck::MemoryType::CalendarRam1k => "pico_calendar_ram512",
        nineto5_sck::MemoryType::CalendarRam2k => "pico_calendar_ram1k",
        nineto5_sck::MemoryType::Calendar128 => "pico_calendar_64",
        nineto5_sck::MemoryType::Vec => {
            panic!("the Pico 2 firmware requires a fixed calendar profile, not `vec`")
        }
    };
    println!("cargo:rustc-cfg={profile_cfg}");

    let mut image: Vec<u8> = package
        .calendar_words()
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect();
    image.extend_from_slice(&package.ram);
    fs::write(out_dir.join("embedded-calendar.bin"), image).expect("write embedded calendar image");
}

fn main() {
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_64)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_2k)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_16k)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_8k)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_4k)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_ram8k)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_ram16k)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_ram4k)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_ram2k)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_128)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_256)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_512)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_1k)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_ram128)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_ram256)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_ram512)");
    println!("cargo:rustc-check-cfg=cfg(pico_calendar_ram1k)");
    println!("cargo:rerun-if-changed=memory.x");
    if env::var_os("CARGO_FEATURE_FIRMWARE").is_none() {
        return;
    }

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set by Cargo"));
    fs::copy("memory.x", out_dir.join("memory.x"))
        .unwrap_or_else(|error| panic!("copy memory.x: {error}"));
    println!("cargo:rustc-link-search={}", out_dir.display());
    println!("cargo:rustc-link-arg-bin=9to5-pico2=-Tlink.x");
    if env::var_os("CARGO_FEATURE_EMBEDDED_CALENDAR").is_some() {
        embedded_calendar(&out_dir);
    } else {
        // The SD startup path currently expects a 16K package image.
        println!("cargo:rustc-cfg=pico_calendar_16k");
    }
}
