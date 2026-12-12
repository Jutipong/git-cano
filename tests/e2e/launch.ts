import { spawn } from 'node:child_process'
import * as fs from 'node:fs'
import * as http from 'node:http'
import * as net from 'node:net'
import * as os from 'node:os'
import * as path from 'node:path'
import { fileURLToPath } from 'node:url'

import { _electron as electron, chromium, webkit, type ElectronApplication, type Page } from '@playwright/test'

export interface AppHandle {
    app: ElectronApplication
    page: Page
    /** Isolated Electron userData dir (settings/recent/localStorage live here). */
    userData: string
    /** Tauri target only: port of the backend's e2e bridge (see `stubOpenDialog`). */
    bridgePort?: number
}

/** Sends one request over the Tauri backend's e2e bridge from the test process. */
async function bridgeCall(port: number, channel: string, args: unknown[]): Promise<unknown> {
    const socket = new WebSocket(`ws://127.0.0.1:${port}`)
    await new Promise<void>((resolve, reject) => {
        socket.addEventListener('open', () => resolve(), { once: true })
        socket.addEventListener('error', () => reject(new Error('bridge connection failed')), { once: true })
    })
    try {
        return await new Promise((resolve, reject) => {
            socket.addEventListener('message', message => {
                const data = JSON.parse(String(message.data)) as { id?: number; ok?: unknown; error?: string }
                if (data.id !== 1) return
                if (data.error !== undefined) reject(new Error(data.error))
                else resolve(data.ok)
            })
            socket.send(JSON.stringify({ id: 1, channel, args }))
        })
    } finally {
        socket.close()
    }
}

/** Makes every folder picker answer with `target` — Electron replaces `dialog.showOpenDialog`, Tauri stubs it over the bridge. */
export async function stubOpenDialog(handle: AppHandle, target: string): Promise<void> {
    if (handle.bridgePort !== undefined) {
        await bridgeCall(handle.bridgePort, 'e2e:stubDialog', [target])
        return
    }
    await handle.app.evaluate(({ dialog }, folder) => {
        const picker = dialog as unknown as { showOpenDialog: () => Promise<{ canceled: boolean; filePaths: string[] }> }
        picker.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })
    }, target)
}

/**
 * Memory held by the app's backend, in bytes: the Electron main process' JS heap, or the Tauri backend process as the OS sees it (there is
 * no JS heap on the Rust side). Used for "stays within a bounded envelope" checks.
 */
export async function mainProcessBytes(handle: AppHandle): Promise<number> {
    if (handle.bridgePort !== undefined) {
        const { procStats } = await import('./proc-stats')
        return procStats(handle.app.process().pid!).memoryMB * 1024 * 1024
    }
    return handle.app.evaluate(() => process.memoryUsage().heapUsed)
}

/**
 * Resizes the app window. Electron sets the outer window size (the macOS title bar takes ~28px of it); the Tauri target renders in a plain
 * browser page, so its viewport gets the matching content size.
 */
export async function setWindowSize(handle: AppHandle, width: number, height: number): Promise<void> {
    if (handle.bridgePort !== undefined) {
        await handle.page.setViewportSize({ width, height: height - 28 })
        return
    }
    await handle.app.evaluate(
        ({ BrowserWindow }, size) => {
            BrowserWindow.getAllWindows()[0]?.setSize(size.width, size.height)
        },
        { width, height }
    )
}

export interface LaunchOptions {
    /** Directory containing the built app (package.json + out/). Defaults to the repo root. */
    appDir?: string
    /** Set false for older builds that cannot survive a `GIT_CANO_LOG_LEVEL` env (pre baseEnv fix). */
    debugLog?: boolean
    /** Extra Electron args (e.g. `--js-flags=--expose-gc` for benchmarks). */
    extraArgs?: string[]
    /**
     * Additional workspace sessions to seed alongside `Main` (which always gets `repoPaths`), e.g. `{ Alt: [pathA, pathB] }` — every
     * workspace's first repo is its active tab.
     */
    workspaces?: Record<string, string[]>
    /** Main-process settings read before the window exists (`settings.json`), e.g. `{ hardwareAcceleration: true }`. */
    appSettings?: Record<string, unknown>
}

/**
 * Launches the built app (out/) with an isolated userData dir and seeds the workspace session so every fixture repo opens as a tab.
 * Isolation relies on Chromium's `--user-data-dir` switch (Electron maps both `userData` and `sessionData` to it), so the real user profile
 * is never touched.
 */
export async function launchApp(repoPaths: string[], options: LaunchOptions = {}): Promise<AppHandle> {
    if (process.env.GITCANO_E2E_TARGET === 'tauri') return launchTauri(repoPaths, options)
    const { appDir = '.', debugLog = true, extraArgs = [], workspaces = {}, appSettings } = options
    const userData = fs.mkdtempSync(path.join(os.tmpdir(), 'git-cano-e2e-userdata-'))
    fs.writeFileSync(path.join(userData, 'recent.json'), JSON.stringify(repoPaths))
    if (appSettings) fs.writeFileSync(path.join(userData, 'settings.json'), JSON.stringify(appSettings))
    const env: Record<string, string> = {
        ...(process.env as Record<string, string>),
    }
    if (debugLog) env.GIT_CANO_LOG_LEVEL = 'debug'
    // Off screen by default so a run does not cover the user's work; GITCANO_E2E_SHOW=1 puts the window back on screen to watch a run.
    if (process.env.GITCANO_E2E_SHOW !== '1') env.GITCANO_E2E_OFFSCREEN = '1'
    delete env.ELECTRON_RENDERER_URL
    delete env.ELECTRON_RUN_AS_NODE

    const app = await electron.launch({ args: ['.', `--user-data-dir=${userData}`, ...extraArgs], cwd: appDir, env })
    const page = await app.firstWindow()

    // Runs on the reload below, before the app scripts: seed the workspace session and spy on
    // URL.revokeObjectURL so the image-diff cleanup can be asserted.
    await seedPage(page, repoPaths, workspaces)
    await page.reload()

    await page.waitForSelector('.repo-tab, .app-empty', { timeout: 60_000 })
    return { app, page, userData }
}

/** Seeds the workspace session (every fixture repo as a tab) and spies on URL.revokeObjectURL — shared by both shells. */
async function seedPage(page: Page, repoPaths: string[], workspaces: Record<string, string[]>): Promise<void> {
    await page.addInitScript(
        ({ paths, extraWorkspaces }: { paths: string[]; extraWorkspaces: Record<string, string[]> }) => {
            const names = ['Main']
            const sessions: Record<string, { paths: string[]; active: number }> = { Main: { paths, active: 0 } }
            for (const [name, workspacePaths] of Object.entries(extraWorkspaces)) {
                names.push(name)
                sessions[name] = { paths: workspacePaths, active: 0 }
            }
            localStorage.setItem('workspace', JSON.stringify({ names, active: 'Main', sessions }))
            const w = window as unknown as { __revokes: number }
            w.__revokes = 0
            const original = URL.revokeObjectURL.bind(URL)
            URL.revokeObjectURL = (url: string) => {
                w.__revokes++
                return original(url)
            }
        },
        { paths: repoPaths, extraWorkspaces: workspaces }
    )
}

// ---- Tauri shell (GITCANO_E2E_TARGET=tauri) ----

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..')

function freePort(): Promise<number> {
    return new Promise((resolve, reject) => {
        const server = net.createServer()
        server.once('error', reject)
        server.listen(0, '127.0.0.1', () => {
            const { port } = server.address() as net.AddressInfo
            server.close(() => resolve(port))
        })
    })
}

async function waitForPort(port: number, timeoutMs: number): Promise<void> {
    const deadline = Date.now() + timeoutMs
    for (;;) {
        // oxlint-disable-next-line no-await-in-loop -- polling until the backend listens
        const ok = await new Promise<boolean>(resolve => {
            const socket = net.connect(port, '127.0.0.1', () => {
                socket.destroy()
                resolve(true)
            })
            socket.once('error', () => resolve(false))
        })
        if (ok) return
        if (Date.now() > deadline) throw new Error(`Tauri e2e bridge did not start on port ${port}`)
        // oxlint-disable-next-line no-await-in-loop -- polling interval
        await new Promise(resolve => setTimeout(resolve, 100))
    }
}

const MIME: Record<string, string> = {
    '.html': 'text/html',
    '.js': 'text/javascript',
    '.css': 'text/css',
    '.svg': 'image/svg+xml',
    '.woff2': 'font/woff2',
    '.png': 'image/png',
    '.wasm': 'application/wasm',
}

/** Serves the Tauri renderer bundle (`out-tauri/`, built by `pnpm tauri:web`). */
function serveRenderer(port: number): http.Server {
    const root = path.join(ROOT, 'out-tauri')
    return http
        .createServer((req, res) => {
            const url = new URL(req.url ?? '/', 'http://localhost')
            const file = path.join(root, decodeURIComponent(url.pathname === '/' ? '/index.html' : url.pathname))
            if (!file.startsWith(root) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
                res.writeHead(404).end()
                return
            }
            res.writeHead(200, { 'content-type': MIME[path.extname(file)] ?? 'application/octet-stream' })
            if (path.basename(file) === 'index.html') {
                // The shipped CSP only allows same-origin + GitHub connections; the test page also needs the bridge socket.
                res.end(fs.readFileSync(file, 'utf8').replace("connect-src 'self'", "connect-src 'self' ws://127.0.0.1:*"))
                return
            }
            fs.createReadStream(file).pipe(res)
        })
        .listen(port, '127.0.0.1')
}

/**
 * Starts the Rust backend in e2e bridge mode (`cargo build --features e2e`, no window) with an isolated data dir, serves the renderer
 * bundle and opens it in Playwright WebKit (WKWebView's engine on macOS) or Chromium (`GITCANO_E2E_BROWSER=chromium`, WebView2's engine).
 * The returned `app` is a stand-in that only supports `close()` and `process()` — specs that call `app.evaluate()` reach into Electron's
 * main process and are Electron-only.
 */
async function launchTauri(repoPaths: string[], options: LaunchOptions): Promise<AppHandle> {
    const { workspaces = {} } = options
    const userData = fs.mkdtempSync(path.join(os.tmpdir(), 'git-cano-e2e-userdata-'))
    fs.writeFileSync(path.join(userData, 'recent.json'), JSON.stringify(repoPaths))
    const binary =
        process.env.GITCANO_TAURI_BIN ??
        path.join(ROOT, 'src-tauri', 'target', 'debug', `git-cano${process.platform === 'win32' ? '.exe' : ''}`)
    if (!fs.existsSync(binary)) throw new Error(`Tauri backend not built: ${binary} (run pnpm test:e2e:tauri)`)
    const [bridgePort, httpPort] = [await freePort(), await freePort()]
    const env: Record<string, string> = {
        ...(process.env as Record<string, string>),
        GIT_CANO_E2E_BRIDGE: String(bridgePort),
        GIT_CANO_DATA_DIR: userData,
    }
    const child = spawn(binary, [], { env, stdio: 'ignore' })
    const server = serveRenderer(httpPort)
    await waitForPort(bridgePort, 30_000)

    const useChromium = process.env.GITCANO_E2E_BROWSER === 'chromium'
    const browserType = useChromium ? chromium : webkit
    const browser = await browserType.launch()
    // Headless Chromium rejects navigator.clipboard without these permissions; WebView2 and WebKit allow it, and WebKit rejects the names.
    const permissions = useChromium ? ['clipboard-read', 'clipboard-write'] : []
    const page = await browser.newPage({ viewport: { width: 1400, height: 872 }, permissions })
    await seedPage(page, repoPaths, workspaces)
    await page.goto(`http://127.0.0.1:${httpPort}/index.html?bridge=${bridgePort}`)
    await page.waitForSelector('.repo-tab, .app-empty', { timeout: 60_000 })

    const app = {
        async close() {
            await browser.close().catch(() => {})
            child.kill()
            server.close()
        },
        process: () => child,
        evaluate: () => {
            throw new Error('app.evaluate() reaches into the Electron main process — not available for the Tauri target')
        },
    } as unknown as ElectronApplication
    return { app, page, userData, bridgePort }
}
