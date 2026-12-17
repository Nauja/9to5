# nineto5-wasm

WebAssembly bindings for compiling, running, and inspecting 9to5 calendars in
browser applications. The crate provides a JavaScript API generated with
`wasm-bindgen`; it does not include a UI or renderer.

## Build

The `wasm` feature is enabled by default. From the workspace root, build the
WebAssembly target and generate JavaScript bindings with `wasm-bindgen`:

```sh
rustup target add wasm32-unknown-unknown
cargo build -p nineto5-wasm --target wasm32-unknown-unknown --release
wasm-bindgen target/wasm32-unknown-unknown/release/nineto5_wasm.wasm \
  --target web --out-dir pkg
```

The repository's `scripts/build-wasm.mjs` performs this build for the website.

## Browser API

- `compileSchedule(source, schedules?)` compiles a `.9t5` source string and
  returns its package. `schedules` is an optional object mapping dependency
  names to source strings.
- `runSchedule(source, input, schedules?)` compiles and runs a schedule, then
  returns `{ output, error }`. Execution is synchronous and limited to 100,000
  instructions.
- `WasmMachine` loads a compiled package and supports bounded execution,
  pending syscall dispatch, input, and machine state inspection for interactive
  players.
- `embedCalendarPng(png, calendar)` embeds a compiled package in a PNG, while
  `loadCalendarPng(png)` extracts it.

The package and PNG APIs exchange JSON-compatible values and byte arrays.
Schedule compilation uses the standard host syscall and type configuration
from `nineto5-host`.

## License

MIT. See the repository [license text](../../LICENSE).
