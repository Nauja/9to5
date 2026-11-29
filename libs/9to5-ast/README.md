# 9to5-ast

TypeScript wrapper around the slim [`nineto5-ast`](../../crates/ast) Rust crate's
WebAssembly module for parsing schedules and classifying instructions.

## Usage

```ts
import { loadAstRuntime } from '9to5-ast';

// Resolve this URL using your app's asset loader or deployment config.
const wasmModuleUrl = resolveAssetUrl('nineto5_ast.js');
const rt = await loadAstRuntime(wasmModuleUrl);

const source = `name: Hello
---
Mon 02 Nov 2026
  09:00 halt
`;
const schedule = rt.parseSchedule(source);
rt.parseInstruction('halt if z');
```

## Build

Run `npm run wasm:build` in the repository to generate:

- `public/wasm/nineto5_ast.js` — bindgen glue
- `public/wasm/nineto5_ast_bg.wasm` — AST module

These are workspace output paths. Deploy them wherever your app serves static
assets and pass the glue module URL to `loadAstRuntime`.

## License

MIT. See the repository [license text](../../LICENSE).
