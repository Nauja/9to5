# Embed on the web

The website hosts a small player at `/embed/player/`. Embed it in another
page with an `<iframe>` and pass a schedule in the URL.

## Embed a website example

The `example` parameter selects a `.9t5` file under the website's
`public/examples/` directory. This URL loads the Hello example:

```html
<iframe
  src="https://nauja.github.io/9to5/embed/player/?example=hello"
  title="9to5 Hello schedule"
  width="100%"
  height="560"
  loading="lazy"
  style="border: 0"
></iframe>
```

The same `/embed/player/` URL is embedded below in an iframe:

::player-embed{path="/embed/player/?example=hello"}

For example, `?example=hello` selects `public/examples/hello.9t5`. Nested
examples use their path below `public/examples/`, without the `.9t5` extension.

## Embed your own schedule

Use `src` to load a schedule hosted at a URL. The schedule server must allow
cross-origin requests when the page and schedule are on different origins.
URL-encode the schedule URL as a query parameter:

```html
<iframe
  src="https://nauja.github.io/9to5/embed/player/?src=https%3A%2F%2Fexample.com%2Fmy-schedule.9t5"
  title="My 9to5 schedule"
  width="100%"
  height="560"
  loading="lazy"
  style="border: 0"
></iframe>
```

For a small source, `p` accepts the UTF-8 schedule text encoded as base64url.
The `encodeEmbedSource` helper from `react-9to5-player` creates this value:

```js
const payload = encodeEmbedSource(scheduleSource);
const url = `https://nauja.github.io/9to5/embed/player/?p=${payload}`;
```

The source can also declare dependencies. By default, the embed player loads
them from the website's `/schedules/` directory. Pass `schedules=<directory
URL>` to use another directory containing `{name}.9t5` files.

## Optional parameters

| Parameter | Effect |
| --- | --- |
| `autoplay=1` | Start execution after the schedule loads. |
| `input=<text>` | Provide the input tape for `brief`. |
| `schedules=<URL>` | Set the directory for dependency schedules. |
| `view=<view>` (source, week, month, or year) | Choose the initial view. Defaults to `week`. |
| `editable=1` | Allow editing the source in source view. Defaults to read-only. |

Combine parameters with `&`, such as
`/embed/player/?example=hello&view=source&editable=1`. Use URL
encoding for values that contain reserved characters. Boolean options also
accept `true` or `yes`; omit the parameter or use `0` to disable them.

Use `/embed/player/` when you want visitors to run a schedule in your page.
