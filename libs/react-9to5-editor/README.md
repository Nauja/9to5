# react-9to5-editor

Prism-highlighted 9to5 source editor with live parse validation via
[`9to5-ast`](../9to5-ast) (Rust AST WASM).

## Usage

```ts
import { NineToFiveCode, NineToFiveSourceEditor } from 'react-9to5-editor';
import 'react-9to5-editor/styles.css';
import 'prism-9to5/styles.css';

const astWasmUrl = resolveAssetUrl('nineto5_ast.js');

<NineToFiveCode code={'09:00 print "Hi"'} as="span" />

<NineToFiveSourceEditor
  value={source}
  onValueChange={setSource}
  validate="schedule"
  wasmUrl={astWasmUrl}
  onValidityChange={(ok) => {
    /* reload a player only when ok */
  }}
/>
```

`resolveAssetUrl` is supplied by the application. Serve the AST WASM glue and
module at whatever URLs fit your deployment, then pass the glue URL in `wasmUrl`.

## License

MIT. See the repository [license text](../../LICENSE).
