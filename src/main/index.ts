import * as path from 'node:path'

import { app, BrowserWindow, Menu, shell, type MenuItemConstructorOptions } from 'electron'

import { onRepoChanged } from './git'
import { registerIpcHandlers } from './ipc'
import { readAppSettings } from './ipc/app'
import { log } from './logger'
import { disposeAllTerminals, onTerminalData, onTerminalExit } from './terminal'
import { initAutoUpdater } from './updater'

let win: BrowserWindow | null = null

const REPO_URL = 'https://github.com/Jutipong/git-cano'

/** Push a fire-and-forget message to the renderer window (menu items use this). */
function sendToRenderer(channel: string, payload?: unknown): void {
    if (win && !win.isDestroyed()) win.webContents.send(channel, payload)
}

onRepoChanged((repoPath, source) => {
    if (win && !win.isDestroyed()) win.webContents.send('repo:changed', repoPath, source)
})

onTerminalData(payload => sendToRenderer('terminal:data', payload))
onTerminalExit(payload => sendToRenderer('terminal:exit', payload))

function createWindow(): void {
    // e2e only (tests/e2e/launch.ts): open off screen without taking focus, so a test run stays out of the user's way. The window must
    // still be shown — a hidden one reports document.hidden, and the app then skips watcher and auto refreshes.
    const offscreen = process.env.GITCANO_E2E_OFFSCREEN === '1'
    win = new BrowserWindow({
        width: 1400,
        height: 900,
        minWidth: 1000,
        minHeight: 600,
        title: 'Git Cano',
        backgroundColor: '#0f0f14',
        ...(offscreen ? { x: -20000, y: -20000, show: false } : {}),
        webPreferences: {
            preload: path.join(__dirname, '../preload/index.mjs'),
            contextIsolation: true,
            nodeIntegration: false,
            sandbox: false,
        },
    })
    if (offscreen) win.showInactive()
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    if (process.env.ELECTRON_RENDERER_URL) {
        void win.loadURL(process.env.ELECTRON_RENDERER_URL)
    } else {
        void win.loadFile(path.join(__dirname, '../renderer/index.html'))
    }
}

/**
 * Windows / Linux get no menu bar: nothing in it was used (What's new lives in the Tools modal), copy/paste work without an
 * Edit menu there, and dropping the default menu also drops its Reload / DevTools / zoom accelerators, so Ctrl+= / Ctrl+- / Ctrl+0
 * stay with the renderer's ui.zoom and Ctrl+W closes the active repo tab.
 *
 * macOS must keep a menu (the screen-top bar always shows one, and without an Edit menu Cmd+C / Cmd+V / Cmd+A never reach the page).
 * It carries no zoom, reload or DevTools items; Cmd+W is freed from File → Close (now Cmd+Shift+W) for the renderer, and the
 * hand-written Window menu holds only What's new and About Git Cano → the repository.
 */
function setupMenu(): void {
    if (process.platform !== 'darwin') {
        Menu.setApplicationMenu(null)
        return
    }
    // macOS app menu, hand-written so the stock About dialog can be hidden —
    // the app links to its repository from Window → About Git Cano instead.
    // No separator right after the hidden About, or a stray line shows at the top.
    const appMenu: MenuItemConstructorOptions = {
        label: app.name,
        submenu: [
            { role: 'about', visible: false },
            { role: 'services' },
            { type: 'separator' },
            { role: 'hide' },
            { role: 'hideOthers' },
            { role: 'unhide' },
            { type: 'separator' },
            { role: 'quit' },
        ],
    }
    const template: MenuItemConstructorOptions[] = [
        appMenu,
        // File → Close owns Cmd+W — rebind it so Cmd+W reaches the renderer.
        { label: 'File', submenu: [{ role: 'close', accelerator: 'Command+Shift+W' }] },
        { role: 'editMenu' },
        { label: 'View', submenu: [{ role: 'togglefullscreen' }] },
        // Hand-written Window menu so it can carry the app's own items.
        {
            label: 'Window',
            submenu: [
                { label: "What's new", click: () => sendToRenderer('changelog:open') },
                { label: 'About Git Cano', click: () => void shell.openExternal(REPO_URL) },
            ],
        },
    ]
    Menu.setApplicationMenu(Menu.buildFromTemplate(template))
}

// GPU off on Windows unless turned on in Settings: the GPU process alone holds ~45 MB and the UI still scrolls at full frame rate
// without it. Chromium only takes this before the app is ready.
if (process.platform === 'win32' && readAppSettings().hardwareAcceleration !== true) app.disableHardwareAcceleration()
// Run Chromium's network service inside the main process instead of its own utility process (~13 MB less). Only renderer fetches
// (GitHub releases, avatars) and update downloads use it — git and AI calls go through Node.
app.commandLine.appendSwitch('enable-features', 'NetworkServiceInProcess2')

app.whenReady().then(() => {
    log('info', 'app', `ready (version ${app.getVersion()}, log level ${process.env.GIT_CANO_LOG_LEVEL ?? 'auto'})`)
    setupMenu()
    initAutoUpdater(() => win)
    registerIpcHandlers()
    createWindow()

    app.on('activate', () => {
        if (BrowserWindow.getAllWindows().length === 0) createWindow()
    })
})

app.on('window-all-closed', () => {
    if (process.platform !== 'darwin') app.quit()
})

// Shells are never persisted — kill every pty on quit so no orphan process survives.
app.on('before-quit', () => disposeAllTerminals())
app.on('quit', () => disposeAllTerminals())
