import path from 'node:path';
import { fileURLToPath } from 'node:url';

const dir = path.dirname(fileURLToPath(import.meta.url));
// Keep local package sources available to the Next app during development.
const prismNineToFiveRoot = path.resolve(dir, 'libs/prism-9to5');
const nineToFiveAstRoot = path.resolve(dir, 'libs/9to5-ast');
const nineToFiveSckRoot = path.resolve(dir, 'libs/9to5-sck');
const editorRoot = path.resolve(dir, 'libs/react-9to5-editor');
const playerRoot = path.resolve(dir, 'libs/react-9to5-player');
const lowMemoryBuild = process.env.NINETO5_LOW_MEMORY === '1';
// Set NEXT_PUBLIC_BASE_PATH (e.g. "/9to5") when deploying under a GitHub Pages project subpath.
const basePath = process.env.NEXT_PUBLIC_BASE_PATH || '';
// Keep `next build` output from replacing chunks used by a running dev server.
const distDir = process.env.NODE_ENV === 'development' ? '.next-dev' : '.next';

/** Desktop CLI download URLs shown on the home page. */
const DOWNLOAD_URL_LINUX =
  'https://github.com/Nauja/9to5/releases/latest/download/9to5-linux-x86_64';
const DOWNLOAD_URL_MACOS =
  'https://github.com/Nauja/9to5/releases/latest/download/9to5-macos-aarch64';
const DOWNLOAD_URL_WINDOWS =
  'https://github.com/Nauja/9to5/releases/latest/download/9to5-windows-x86_64.exe';
const DOWNLOAD_URL_LINUX_SLIM = 'https://github.com/Nauja/9to5';
const DOWNLOAD_URL_MACOS_SLIM = 'https://github.com/Nauja/9to5';
const DOWNLOAD_URL_WINDOWS_SLIM = 'https://github.com/Nauja/9to5';
const DOWNLOAD_URL_SCK_LINUX =
  'https://github.com/Nauja/9to5/releases/latest/download/9to5-sck-linux-x86_64';
const DOWNLOAD_URL_SCK_MACOS =
  'https://github.com/Nauja/9to5/releases/latest/download/9to5-sck-macos-aarch64';
const DOWNLOAD_URL_SCK_WINDOWS =
  'https://github.com/Nauja/9to5/releases/latest/download/9to5-sck-windows-x86_64.exe';

/** @type {import('next').NextConfig} */
const nextConfig = {
  experimental: { externalDir: true, ...(lowMemoryBuild ? { cpus: 1 } : {}) },
  distDir,
  output: 'export',
  trailingSlash: true,
  images: { unoptimized: true },
  // The static site is exported by Next; linting remains an explicit separate command.
  eslint: { ignoreDuringBuilds: true },
  env: {
    NEXT_PUBLIC_DOWNLOAD_URL_LINUX:
      process.env.NEXT_PUBLIC_DOWNLOAD_URL_LINUX || DOWNLOAD_URL_LINUX,
    NEXT_PUBLIC_DOWNLOAD_URL_MACOS:
      process.env.NEXT_PUBLIC_DOWNLOAD_URL_MACOS || DOWNLOAD_URL_MACOS,
    NEXT_PUBLIC_DOWNLOAD_URL_WINDOWS:
      process.env.NEXT_PUBLIC_DOWNLOAD_URL_WINDOWS || DOWNLOAD_URL_WINDOWS,
    NEXT_PUBLIC_DOWNLOAD_URL_LINUX_SLIM:
      process.env.NEXT_PUBLIC_DOWNLOAD_URL_LINUX_SLIM || DOWNLOAD_URL_LINUX_SLIM,
    NEXT_PUBLIC_DOWNLOAD_URL_MACOS_SLIM:
      process.env.NEXT_PUBLIC_DOWNLOAD_URL_MACOS_SLIM || DOWNLOAD_URL_MACOS_SLIM,
    NEXT_PUBLIC_DOWNLOAD_URL_WINDOWS_SLIM:
      process.env.NEXT_PUBLIC_DOWNLOAD_URL_WINDOWS_SLIM || DOWNLOAD_URL_WINDOWS_SLIM,
    NEXT_PUBLIC_DOWNLOAD_URL_SCK_LINUX:
      process.env.NEXT_PUBLIC_DOWNLOAD_URL_SCK_LINUX || DOWNLOAD_URL_SCK_LINUX,
    NEXT_PUBLIC_DOWNLOAD_URL_SCK_MACOS:
      process.env.NEXT_PUBLIC_DOWNLOAD_URL_SCK_MACOS || DOWNLOAD_URL_SCK_MACOS,
    NEXT_PUBLIC_DOWNLOAD_URL_SCK_WINDOWS:
      process.env.NEXT_PUBLIC_DOWNLOAD_URL_SCK_WINDOWS || DOWNLOAD_URL_SCK_WINDOWS,
  },
  ...(basePath ? { basePath, assetPrefix: basePath } : {}),
  webpack: (config) => {
    // Trailing `$` = exact match. Without it, `prism-9to5` also prefixes
    // `prism-9to5/language` → `…/index.ts/language` and breaks resolution.
    config.resolve.alias = {
      ...config.resolve.alias,
      'prism-9to5$': path.join(prismNineToFiveRoot, 'src/index.ts'),
      'prism-9to5/styles.css': path.join(prismNineToFiveRoot, 'styles.css'),
      'prism-9to5/language': path.join(prismNineToFiveRoot, 'src/language.ts'),
      '9to5-ast$': path.join(nineToFiveAstRoot, 'src/index.ts'),
      '9to5-sck$': path.join(nineToFiveSckRoot, 'src/index.ts'),
      'react-9to5-editor$': path.join(editorRoot, 'src/index.ts'),
      'react-9to5-editor/styles.css': path.join(editorRoot, 'styles.css'),
      'react-9to5-player$': path.join(playerRoot, 'src/index.ts'),
      'react-9to5-player/styles.css': path.join(playerRoot, 'src/styles.css'),
    };
    return config;
  },
  turbopack: {
    resolveAlias: {
      'prism-9to5': 'libs/prism-9to5/src/index.ts',
      'prism-9to5/styles.css': 'libs/prism-9to5/styles.css',
      'prism-9to5/language': 'libs/prism-9to5/src/language.ts',
      '9to5-ast': 'libs/9to5-ast/src/index.ts',
      '9to5-sck': 'libs/9to5-sck/src/index.ts',
      'react-9to5-editor': 'libs/react-9to5-editor/src/index.ts',
      'react-9to5-editor/styles.css': 'libs/react-9to5-editor/styles.css',
      'react-9to5-player': 'libs/react-9to5-player/src/index.ts',
      'react-9to5-player/styles.css': 'libs/react-9to5-player/src/styles.css',
    },
  },
};

export default nextConfig;
