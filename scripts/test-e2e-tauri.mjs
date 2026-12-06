// Runs the Playwright suite against the Tauri shell (spike): builds the renderer bundle (`out-tauri/`) and the backend with the
// cargo `e2e` feature (the localhost test bridge), then runs Playwright with GITCANO_E2E_TARGET=tauri. Extra arguments go to
// Playwright (e.g. a spec file). Cross-platform on purpose — `VAR=value cmd` does not work in Windows shells.
import { spawnSync } from 'node:child_process'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
// pnpm is a .cmd shim on Windows, which only spawns through a shell.
const shell = process.platform === 'win32'

function run(cmd, args, env = process.env) {
    const result = spawnSync(cmd, args, { cwd: root, shell, stdio: 'inherit', env })
    if (result.status !== 0) process.exit(result.status ?? 1)
}

run('pnpm', ['exec', 'vite', 'build', '--config', 'vite.tauri.config.ts'])
run('cargo', ['build', '--manifest-path', join('src-tauri', 'Cargo.toml'), '--features', 'e2e'])
run('pnpm', ['exec', 'playwright', 'test', ...process.argv.slice(2)], { ...process.env, GITCANO_E2E_TARGET: 'tauri' })
