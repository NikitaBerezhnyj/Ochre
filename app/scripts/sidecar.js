import { execSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';

// Tauri bundles a sidecar from a file named after the target triple.
execSync('cargo build --release --locked -p ochre-cli', { stdio: 'inherit' });
const triple = execSync('rustc -vV', { encoding: 'utf8' }).match(/^host: (\S+)/m)[1];
const exe = process.platform === 'win32' ? '.exe' : '';
mkdirSync('src-tauri/binaries', { recursive: true });
copyFileSync(`../target/release/ochre${exe}`, `src-tauri/binaries/ochre-${triple}${exe}`);
