// Builds the signed Windows installer of the Tauri shell and the in-app update feed, into release/:
//   git-cano-tauri-<version>-setup.exe, its .sig, and latest.json (what tauri-plugin-updater reads from the latest GitHub release).
//
// Signing key: TAURI_SIGNING_PRIVATE_KEY (the key itself or a path to it), else %USERPROFILE%\.tauri\git-cano.key; its password comes
// from TAURI_SIGNING_PRIVATE_KEY_PASSWORD. The key is never printed. Updater artifacts are switched on only here (through
// --config), so ordinary `tauri build` / `tauri dev` runs need no key.
import { spawnSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, resolve } from 'node:path'

const REPO = 'Jutipong/git-cano'
const root = resolve(import.meta.dirname, '..')
const tauriConfig = JSON.parse(readFileSync(join(root, 'src-tauri', 'tauri.conf.json'), 'utf8'))
const { productName } = tauriConfig
// The Tauri version is its own (e.g. a preview line ahead of Electron), unless the config points at package.json.
const version = tauriConfig.version.endsWith('.json')
    ? JSON.parse(readFileSync(join(root, 'src-tauri', tauriConfig.version), 'utf8')).version
    : tauriConfig.version

if (process.platform !== 'win32') {
    console.error('tauri-release: in-app updates exist only for the Windows build; run this on Windows.')
    process.exit(1)
}
// The CLI checks the signature against this key only after the full build, so fail before spending minutes on it.
if (!tauriConfig.plugins?.updater?.pubkey) {
    console.error('tauri-release: plugins.updater.pubkey in src-tauri/tauri.conf.json is empty (see docs/tauri-release.md).')
    process.exit(1)
}
if (!process.env.TAURI_SIGNING_PRIVATE_KEY) {
    const defaultKey = join(homedir(), '.tauri', 'git-cano.key')
    if (!existsSync(defaultKey)) {
        console.error(`tauri-release: no signing key — set TAURI_SIGNING_PRIVATE_KEY or create ${defaultKey} (see docs/tauri-release.md).`)
        process.exit(1)
    }
    process.env.TAURI_SIGNING_PRIVATE_KEY = defaultKey
}

// pnpm is a .cmd shim, so the build runs through cmd, which would strip the quotes of an inline JSON argument: use a file instead.
const targetDir = join(root, 'src-tauri', 'target')
const updaterConfig = join(targetDir, 'updater-artifacts.conf.json')
mkdirSync(targetDir, { recursive: true })
writeFileSync(updaterConfig, JSON.stringify({ bundle: { createUpdaterArtifacts: true } }))
const build = spawnSync('pnpm', ['tauri', 'build', '--bundles', 'nsis', '--ci', '--config', `"${updaterConfig}"`], {
    cwd: root,
    stdio: 'inherit',
    shell: true,
})
if (build.status !== 0) process.exit(build.status ?? 1)

const bundleDir = join(root, 'src-tauri', 'target', 'release', 'bundle', 'nsis')
const builtInstaller = join(bundleDir, `${productName}_${version}_x64-setup.exe`)
if (!existsSync(`${builtInstaller}.sig`)) {
    console.error(`tauri-release: ${builtInstaller}.sig is missing — was the build signed?`)
    process.exit(1)
}

const releaseDir = join(root, 'release')
const installerName = `git-cano-tauri-${version}-setup.exe`
mkdirSync(releaseDir, { recursive: true })
copyFileSync(builtInstaller, join(releaseDir, installerName))
copyFileSync(`${builtInstaller}.sig`, join(releaseDir, `${installerName}.sig`))

const feed = {
    version,
    pub_date: new Date().toISOString(),
    platforms: {
        'windows-x86_64': {
            signature: readFileSync(`${builtInstaller}.sig`, 'utf8').trim(),
            url: `https://github.com/${REPO}/releases/download/v${version}/${installerName}`,
        },
    },
}
writeFileSync(join(releaseDir, 'latest.json'), `${JSON.stringify(feed, null, 2)}\n`)
process.stdout.write(`tauri-release: release/${installerName}, release/${installerName}.sig, release/latest.json (v${version})\n`)
