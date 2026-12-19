# nineto5-png

Embed or extract a serialized `.9t5c` calendar in a PNG's `tEXt` chunk.

## Usage

```rust,no_run
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use nineto5_png::{embed_calendar_file, load_calendar_path};

// Embed an existing `.9t5c` calendar into a PNG.
let png = std::fs::read("calendar.png")?;
let embedded = embed_calendar_file(&png, "calendar.9t5c")?;
std::fs::write("calendar.png", embedded)?;

// Later, recover the embedded `.9t5c` calendar.
let package = load_calendar_path("calendar.png")?;
# Ok(())
# }
```

With the `render` feature, render a compiled calendar as a PNG image. The
calendar can be produced by `nineto5-sck` or loaded from an existing `.9t5c`
file:

```rust,no_run
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# #[cfg(feature = "render")]
# {
use nineto5_png::calendar_to_png;

let package = nineto5_png::load_calendar_path("hello.9t5c")?;
let png = calendar_to_png(&package)?;
# }
# Ok(())
# }
```

Rendering creates the visual calendar image only; it does not embed a calendar.
Embed a compiled `.9t5c` calendar separately with `embed_calendar_buffer` or
`embed_calendar_file`. `load_calendar_path` decodes the embedded payload as a
`nineto5_lang::Package`, preserving its selected calendar profile.

## License

MIT. See the repository [license text](../../LICENSE).
