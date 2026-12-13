import { resolve } from 'node:path'

import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'electron-vite'
import Icons from 'unplugin-icons/vite'

export default defineConfig({
    main: {
        resolve: {
            alias: { '@shared': resolve(__dirname, 'src/shared') },
        },
        build: {
            rollupOptions: {
                // node-pty stays external: its CJS loader requires prebuilt .node files with paths
                // relative to its own lib folder, which breaks once it is bundled into out/main.
                external: ['electron', 'electron-updater', 'node-pty', 'simple-git'],
            },
        },
    },
    preload: {
        resolve: {
            alias: { '@shared': resolve(__dirname, 'src/shared') },
        },
    },
    renderer: {
        root: 'src/renderer',
        server: {
            // Vite's default 5173 falls inside the TCP range Windows NAT (Hyper-V / WSL / Docker) reserves at boot,
            // so the dev server failed with `listen EACCES`.
            port: 5273,
        },
        resolve: {
            alias: {
                '@shared': resolve(__dirname, 'src/shared'),
                '@': resolve(__dirname, 'src/renderer/src'),
            },
        },
        plugins: [
            vue(),
            Icons({
                compiler: 'vue3',
                autoInstall: false,
            }),
        ],
        // Folds the Tauri-only branch in src/renderer/src/main.ts away so this bundle never ships the Tauri adapter.
        define: {
            'import.meta.env.GIT_CANO_SHELL': 'undefined',
        },
        optimizeDeps: {
            include: ['vue', 'pinia', 'pinia-plugin-persistedstate', 'dompurify', 'marked'],
            entries: ['./src/renderer/src/**/*.vue'],
        },
        build: {
            rollupOptions: {
                input: 'index.html',
            },
        },
    },
})
