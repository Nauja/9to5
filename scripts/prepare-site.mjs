import { execFileSync, spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const siteRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const dev = process.argv[2] === '--dev';
const lowMemory = process.argv.includes('--low-memory');

execFileSync(process.execPath, [path.join(siteRoot, 'scripts', 'gen-manifests.mjs')], {
  cwd: siteRoot,
  stdio: 'inherit',
});

execFileSync(process.execPath, [
  path.join(siteRoot, 'scripts', 'build-wasm.mjs'),
  ...(lowMemory ? ['--low-memory'] : []),
], {
  cwd: siteRoot,
  stdio: 'inherit',
});

if (dev) {
  const require = createRequire(import.meta.url);
  const next = spawn(process.execPath, [
    require.resolve('next/dist/bin/next'),
    'dev', '--port', '3001', ...process.argv.slice(3),
  ], {
    cwd: siteRoot,
    env: process.env,
    stdio: 'inherit',
  });
  for (const signal of ['SIGINT', 'SIGTERM']) {
    process.once(signal, () => next.kill(signal));
  }
  next.on('exit', (code, signal) => {
    process.exitCode = code ?? (signal === 'SIGINT' ? 130 : 143);
  });
}
