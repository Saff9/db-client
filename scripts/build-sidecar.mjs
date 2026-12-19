// Build qf-server and place it where Tauri expects bundled sidecars:
// apps/desktop/src-tauri/binaries/qf-server-<target-triple>[.exe]
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

function run(cmd, args) {
  return execFileSync(cmd, args, { cwd: root, encoding: 'utf8', stdio: 'pipe' }).trim();
}

function hostTriple() {
  try {
    const triple = run('rustc', ['--print', 'host-tuple']);
    if (triple) return triple;
  } catch {
    // Rust < 1.84 does not support --print host-tuple.
  }
  const version = run('rustc', ['-Vv']);
  const line = version.split(/\r?\n/).find((l) => l.startsWith('host:'));
  if (!line) throw new Error('Could not determine Rust host triple');
  return line.slice('host:'.length).trim();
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
const binariesDir = path.join(root, 'apps', 'desktop', 'src-tauri', 'binaries');
const destination = path.join(binariesDir, `qf-server-${triple}${ext}`);

mkdirSync(binariesDir, { recursive: true });
copyFileSync(source, destination);
console.log(`Sidecar ready: ${destination}`);
