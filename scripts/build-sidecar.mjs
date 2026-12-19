// Build qf-server and place it where Tauri expects bundled sidecars:
// apps/desktop/src-tauri/binaries/qf-server-<target-triple>[.exe]
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, statSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

function run(cmd, args) {
  return execFileSync(cmd, args, { cwd: root, encoding: 'utf8', stdio: 'pipe' }).trim();
}

function hostTriple() {
  try {
    const triple = run('rustc', ['--print', 'host-tuple']);
    if (triple && triple.includes('-')) return triple;
  } catch {
    // Rust < 1.84 does not support --print host-tuple.
  }
  const version = run('rustc', ['-Vv']);
  const line = version.split(/\r?\n/).find((l) => l.startsWith('host:'));
  if (!line) throw new Error('Could not determine Rust host triple');
  return line.slice('host:'.length).trim();
}

// Tauri derives the sidecar filename from Cargo's TARGET, while this script has
// historically used rustc's host triple. They normally match, but CI runners can
// report different ABI suffixes. Stage every plausible name for this host arch so
// the build script can never fail on a suffix mismatch.
function sidecarTriples(triple) {
  const arch = triple.split('-')[0];
  const names = new Set([triple]);

  if (process.platform === 'win32') {
    names.add(`${arch}-pc-windows-msvc`);
    names.add(`${arch}-pc-windows-gnu`);
  } else if (process.platform === 'darwin') {
    names.add(`${arch}-apple-darwin`);
  } else {
    names.add(`${arch}-unknown-linux-gnu`);
    names.add(`${arch}-unknown-linux-musl`);
  }

  return [...names].filter((name) => name.split('-').length >= 3);
}

const triple = hostTriple();
const metadata = JSON.parse(run('cargo', ['metadata', '--no-deps', '--format-version', '1']));
const targetDir = metadata.target_directory;

console.log(`Building qf-server sidecar for ${triple}...`);
execFileSync('cargo', ['build', '--release', '-p', 'qf-server'], {
  cwd: root,
  stdio: 'inherit',
});

const ext = process.platform === 'win32' ? '.exe' : '';
const source = path.join(targetDir, 'release', `qf-server${ext}`);
if (!existsSync(source)) {
  throw new Error(`qf-server build output not found: ${source}`);
}

const binariesDir = path.join(root, 'apps', 'desktop', 'src-tauri', 'binaries');
mkdirSync(binariesDir, { recursive: true });
writeFileSync(path.join(binariesDir, '.sidecar-source'), source);

for (const sidecarTriple of sidecarTriples(triple)) {
  const destination = path.join(binariesDir, `qf-server-${sidecarTriple}${ext}`);
  copyFileSync(source, destination);
  if (statSync(destination).size === 0) {
    throw new Error(`Sidecar copy is empty: ${destination}`);
  }
  console.log(`Sidecar ready: ${destination}`);
}

const expected = path.join(binariesDir, `qf-server-${triple}${ext}`);
if (!existsSync(expected)) {
  throw new Error(`Expected Tauri sidecar is missing: ${expected}`);
}
