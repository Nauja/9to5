# react-9to5-player

Minimal read-only React player for 9to5 schedule source. It compiles schedules with SCK and runs them through the Rust WebAssembly language runtime, showing the week calendar, playback controls, and printer output.

```tsx
import { SchedulePlayer } from 'react-9to5-player';
import 'react-9to5-player/styles.css';

export function Preview({ source }: { source: string }) {
  return <SchedulePlayer schedule={source} />;
}
```

Provide source text for every declared schedule dependency explicitly:

```tsx
<SchedulePlayer schedule={mainSource} schedules={{ Mat: matSource }} />
```

For URL-based dependency loading, point `schedulesBaseUrl` at a directory
containing `{schedule-name}.9t5` files. Explicit entries in `schedules` take
priority:

```tsx
<SchedulePlayer
  schedule={mainSource}
  schedulesBaseUrl="https://example.com/schedules"
/>
```

The package also exports helpers for resolving or encoding schedule embeds.
