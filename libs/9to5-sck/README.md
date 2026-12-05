# 9to5-sck

TypeScript wrapper around the slim [`nineto5-sck`](../../crates/sck) crate, compiled to WebAssembly.

## Usage

```ts
import { loadSckRuntime } from '9to5-sck';

// Resolve the WASM module using your app's asset loader.
const wasmModuleUrl = resolveAssetUrl('nineto5_sck.js');
const rt = await loadSckRuntime(wasmModuleUrl);
const source = `name: Add
---
Mon 2 Nov 2026
  09:00 shelve 7
  10:00 shelve 5
  11:00 uadd
  12:00 unshelve
  13:00 print
  14:00 halt
`;
const packageImage = rt.compileSchedule(source);
const rom = packageImage.rom;
const ram = packageImage.ram;
```

The compiled package keeps ROM and RAM separate and includes address-space counts
and source metadata. Use `rom` for calendar words and `ram` for writable data.

## Build

Run `npm run wasm:build` in the repository to generate:

- `public/wasm/nineto5_sck.js` — bindgen glue
- `public/wasm/nineto5_sck_bg.wasm` — SCK module

These are workspace output paths; deploy them wherever your app serves static
assets and pass that location to `loadSckRuntime`.

## License

MIT. See the repository [license text](../../LICENSE).
