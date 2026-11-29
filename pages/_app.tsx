import type { AppProps } from 'next/app';
import 'bootstrap/dist/css/bootstrap.min.css';
import '../styles/bootstrap-overrides.css';
import '../styles/wasm-host.css';
import 'prism-9to5/styles.css';
import 'react-9to5-editor/styles.css';
import 'react-9to5-player/styles.css';

export default function MyApp({ Component, pageProps }: AppProps) {
  return <Component {...pageProps} />;
}
