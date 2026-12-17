import { execFileSync, spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const siteRoot = fileURLToPath(new URL('../', import.meta.url));
const buildDir = path.resolve(siteRoot, process.env.CARGO_TARGET_DIR || 'target');
const outputDir = path.join(siteRoot, 'public', 'wasm');
const target = 'wasm32-unknown-unknown';
const lowMemory = process.argv.includes('--low-memory');

if (spawnSync('wasm-bindgen', ['--version'], { stdio: 'ignore' }).error?.code === 'ENOENT') {
  console.error('Install wasm-bindgen with cargo install wasm-bindgen-cli --version 0.2.100 --locked');
  process.exit(1);
}

const modules = [
  { crate: 'nineto5-ast', output: 'nineto5_ast', flags: ['--lib', '--crate-type', 'cdylib'], command: 'rustc' },
  { crate: 'nineto5-wasm', output: 'nineto5_sck', flags: [], command: 'build' },
];

mkdirSync(buildDir, { recursive: true });
const stagingDir = mkdtempSync(path.join(buildDir, 'site-wasm-'));

try {
  for (const { crate, output, flags, command } of modules) {
    const targetDir = path.join(buildDir, 'wasm-language');
    const cargoArgs = [
      command, '--locked', '-p', crate, '--target', target, '--release',
      ...flags, '--features', 'wasm',
      ...(lowMemory ? ['--jobs', '1'] : []),
    ];
    execFileSync('cargo', cargoArgs, {
      cwd: siteRoot,
      // Browser workloads benefit from speed over the release profile's size optimization.
      env: {
        ...process.env,
        CARGO_TARGET_DIR: targetDir,
        CARGO_PROFILE_RELEASE_OPT_LEVEL: '3',
        ...(lowMemory ? {
          CARGO_BUILD_JOBS: '1',
          CARGO_PROFILE_RELEASE_LTO: 'false',
          CARGO_PROFILE_RELEASE_CODEGEN_UNITS: '16',
        } : {}),
      },
      stdio: 'inherit',
    });

    const artifact = path.join(targetDir, target, 'release', `${crate.replaceAll('-', '_')}.wasm`);
    execFileSync('wasm-bindgen', [
      '--target', 'web', '--out-dir', stagingDir, '--out-name', output, artifact,
    ], { stdio: 'inherit' });
  }

  cpSync(stagingDir, outputDir, { recursive: true });
  for (const { output } of modules) {
    rmSync(path.join(outputDir, `${output}.wasm`), { force: true });
  }
} finally {
  rmSync(stagingDir, { recursive: true, force: true });
}
