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
        // Hide the Windows/Linux menu bar but keep the menu attached: its accelerators (Ctrl+Shift+W, reload, DevTools, F11) stay
        // registered, and Alt still reveals the bar for What's new / About.
        autoHideMenuBar: true,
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
 * Replace the default application menu so its Zoom In/Out/Reset accelerators (Ctrl+= / Ctrl+- / Ctrl+0) can't fight the app's own ui.zoom
 * setting — zoom is owned by the renderer's ui store (which drives Electron page zoom through webFrame) instead. Ctrl/Cmd+W is also freed
 * from the native Close-window role so it closes the active repo tab instead (window close stays available via Ctrl/Cmd+Shift+W).
 *
 * The Window menu is hand-written on both platforms (the stock `windowMenu` role can't be extended) and carries only the app's own items:
 * What's new, and About Git Cano → the repository.
 */
function setupMenu(): void {
    const isMac = process.platform === 'darwin'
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
    // Keep the Close role alive but invisible on Windows/Linux — removing the item
    // outright would take the Ctrl/Cmd+Shift+W close-window accelerator with it.
    const hiddenClose: MenuItemConstructorOptions = { role: 'close', accelerator: 'CommandOrControl+Shift+W', visible: false }
    const template: MenuItemConstructorOptions[] = [
        ...(isMac ? [appMenu] : []),
        // File → Close owns Cmd+W on macOS — rebind it so Cmd+W reaches the renderer.
        isMac ? { label: 'File', submenu: [{ role: 'close', accelerator: 'Command+Shift+W' }] } : { role: 'fileMenu' },
        { role: 'editMenu' },
        {
            label: 'View',
            submenu: [
                { role: 'reload' },
                { role: 'forceReload' },
                { role: 'toggleDevTools' },
                { type: 'separator' },
                { role: 'togglefullscreen' },
            ],
        },
        // Hand-written Window menu (both platforms) so it can carry the app's own items.
        {
            label: 'Window',
            submenu: [
                { label: "What's new", click: () => sendToRenderer('changelog:open') },
                { label: 'About Git Cano', click: () => void shell.openExternal(REPO_URL) },
                ...(isMac ? [] : [hiddenClose]),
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
