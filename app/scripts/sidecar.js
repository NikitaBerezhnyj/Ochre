import { execSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';

// Tauri bundles a sidecar from a file named after the target triple.
execSync('cargo build --release -p ochre-cli', { stdio: 'inherit' });
mkdirSync('src-tauri/binaries', { recursive: true });
copyFileSync('../target/release/ochre.exe', 'src-tauri/binaries/ochre-x86_64-pc-windows-msvc.exe');
