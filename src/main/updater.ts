import { app, shell, type BrowserWindow } from 'electron'
import type { AppUpdater } from 'electron-updater'

import { log, summarize } from './logger'

/** Retry pauses for transient failures; 3 extra attempts, ~7s total worst case. */
const RETRY_DELAYS_MS = [1000, 2000, 4000]

let getWin: () => BrowserWindow | null = () => null
let started = false
let updaterPromise: Promise<AppUpdater> | null = null

function rawMessage(err: unknown): string {
    return err instanceof Error ? err.message : String(err)
}

/** 5xx from the release CDN and momentary network failures are worth repeating; everything else is final. */
function isTransient(err: unknown): boolean {
    const message = rawMessage(err)
    return /\b5\d{2}\b/.test(message) || /net::|ETIMEDOUT|ECONNRESET|ECONNREFUSED|EAI_AGAIN|socket hang up|Gateway Time-out/i.test(message)
}

/** Short user-facing text — the raw electron-updater error dumps a whole HTML body into the dialog. */
function friendlyMessage(err: unknown): string {
    const message = rawMessage(err)
    const status = /\b(5\d{2})\b/.exec(message)?.[1]
    if (status) return `GitHub is temporarily unavailable (HTTP ${status}). Try again in a moment.`
    if (/net::|ETIMEDOUT|ECONNRESET|ECONNREFUSED|EAI_AGAIN|socket hang up/i.test(message)) {
        return 'Could not reach GitHub. Check your connection and try again.'
    }
    return message.replace(/^Error:\s*/, '')
}

async function withRetry<T>(label: string, run: () => Promise<T>): Promise<T> {
    for (let attempt = 0; ; attempt++) {
        try {
            // Sequential by design: each retry depends on the previous failure.
            // oxlint-disable-next-line no-await-in-loop
            return await run()
        } catch (err) {
            const delay = RETRY_DELAYS_MS[attempt]
            if (delay === undefined || !isTransient(err)) {
                log('warn', 'updater', `${label} failed: ${friendlyMessage(err)}`)
                throw new Error(friendlyMessage(err))
            }
            log('warn', 'updater', `${label} failed (attempt ${attempt + 1}), retrying in ${delay}ms: ${friendlyMessage(err)}`)
            // oxlint-disable-next-line no-await-in-loop
            await new Promise(resolve => setTimeout(resolve, delay))
        }
    }
}

function majorOf(version: string): number {
    return Number.parseInt(version.trim().replace(/^v/i, ''), 10) || 0
}

/** True only for the installed Windows build (NSIS Setup .exe). macOS stays manual (unsigned dmg). Dev is never auto. */
export function isAutoUpdateSupported(): boolean {
    if (process.platform !== 'win32') return false
    if (!app.isPackaged) return false
    return true
}

function send(channel: string, payload?: unknown): void {
    try {
        const w = getWin()
        if (w && !w.isDestroyed()) w.webContents.send(channel, payload)
    } catch {}
}

/** Remembers the window for update events. electron-updater itself loads on the first download (see loadUpdater). */
export function initAutoUpdater(getWindow: () => BrowserWindow | null): void {
    getWin = getWindow
    if (started) return
    started = true
    log('info', 'updater', isAutoUpdateSupported() ? 'auto-update ready (win32 nsis)' : 'auto-update disabled (manual download only)')
}

/**
 * electron-updater pulls in ~150 modules (fs-extra, js-yaml, semver, …) that only a download or install needs; update checks run
 * in the renderer against the GitHub API. Loading it here instead of at startup keeps them out of every session that never updates.
 */
function loadUpdater(): Promise<AppUpdater> {
    updaterPromise ??= import('electron-updater').then(mod => {
        // A CJS package through a native import(): Node puts module.exports on default.
        const autoUpdater = mod.default.autoUpdater
        configureUpdater(autoUpdater)
        return autoUpdater
    })
    return updaterPromise
}

function configureUpdater(autoUpdater: AppUpdater): void {
    autoUpdater.logger = {
        info: (message?: unknown) => log('info', 'updater', summarize(message)),
        warn: (message?: unknown) => log('warn', 'updater', summarize(message)),
        error: (message?: unknown) => log('error', 'updater', summarize(message)),
        debug: (message?: unknown) => log('debug', 'updater', summarize(message)),
    }
    autoUpdater.autoDownload = false
    autoUpdater.autoInstallOnAppQuit = true
    autoUpdater.on('download-progress', progress => {
        send('update:progress', {
            percent: Math.round(progress.percent),
            bytesPerSecond: Math.round(progress.bytesPerSecond),
            transferred: progress.transferred,
            total: progress.total,
        })
    })
    autoUpdater.on('update-downloaded', info => {
        log('info', 'updater', `downloaded ${info.version}`)
        send('update:downloaded', { version: info.version })
    })
    autoUpdater.on('error', err => {
        const message = friendlyMessage(err)
        log('warn', 'updater', `error ${message}`)
        send('update:error', message)
    })
}

/** Re-validates via the feed, then downloads. Resolves with the downloaded version. */
export async function downloadUpdate(): Promise<string> {
    if (!isAutoUpdateSupported()) throw new Error('Automatic download is only available in the installed Windows app')
    const autoUpdater = await loadUpdater()
    const result = await withRetry('checkForUpdates', () => autoUpdater.checkForUpdates())
    const info = result?.updateInfo
    if (!info || !info.version) throw new Error('No update found')
    // The Electron app ships 1.x only; 2.x is the Tauri app. electron-updater follows the release marked "latest", so refuse a release of
    // another major line even if one is ever marked latest by mistake.
    if (majorOf(info.version) !== majorOf(app.getVersion())) {
        log('warn', 'updater', `ignoring ${info.version}: not this app's version line`)
        throw new Error('No update found')
    }
    log('info', 'updater', `downloading ${info.version}`)
    await withRetry('downloadUpdate', () => autoUpdater.downloadUpdate())
    return info.version
}

/** Restarts the app to install the downloaded update. */
export async function installUpdate(): Promise<void> {
    if (!isAutoUpdateSupported()) throw new Error('Automatic install is only available in the installed Windows app')
    const autoUpdater = await loadUpdater()
    autoUpdater.quitAndInstall(false, true)
}

/** Manual fallback for macOS / dev — opens the release page in a browser. */
export async function openReleasePage(url: string): Promise<void> {
    const target = String(url || '').trim()
    if (!/^https:\/\//i.test(target)) throw new Error('Invalid release URL')
    await shell.openExternal(target)
}
