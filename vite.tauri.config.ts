import { resolve } from 'node:path'

import vue from '@vitejs/plugin-vue'
import Icons from 'unplugin-icons/vite'
import { defineConfig } from 'vite'

/**
 * Renderer-only build for the Tauri shell (`src-tauri/`). Mirrors the `renderer` block of `electron.vite.config.ts` so both shells load the
 * same Vue app; output goes to `out-tauri/` so it never lands inside the Electron package (`out/**`).
 */
export default defineConfig({
    root: resolve(__dirname, 'src/renderer'),
    // Tauri serves the bundle from a custom protocol, so asset URLs must be relative.
    base: './',
    clearScreen: false,
    resolve: {
        alias: {
            '@shared': resolve(__dirname, 'src/shared'),
            '@': resolve(__dirname, 'src/renderer/src'),
        },
    },
    plugins: [
        // The page's CSP meta is written for Electron. A meta policy applies on top of the one Tauri sends (`tauri.conf.json`), so
        // without Tauri's IPC origins every invoke was blocked from its fetch transport and fell back to the slower postMessage one.
        {
            name: 'tauri-ipc-csp',
            transformIndexHtml: html => html.replace("connect-src 'self'", "connect-src 'self' ipc: http://ipc.localhost"),
        },
        vue(),
        Icons({
            compiler: 'vue3',
            autoInstall: false,
        }),
    ],
    optimizeDeps: {
        include: ['vue', 'pinia', 'pinia-plugin-persistedstate', 'dompurify', 'marked'],
        entries: ['./src/**/*.vue'],
    },
    define: {
        'import.meta.env.GIT_CANO_SHELL': JSON.stringify('tauri'),
    },
    server: {
        port: 5174,
        strictPort: true,
    },
    envPrefix: ['VITE_', 'TAURI_ENV_'],
    build: {
        outDir: resolve(__dirname, 'out-tauri'),
        emptyOutDir: true,
        // WKWebView on macOS 13+ / WebView2 (Chromium) on Windows.
        target: ['safari16', 'chrome120'],
        rollupOptions: {
            input: resolve(__dirname, 'src/renderer/index.html'),
        },
    },
})
