/// <reference types="vite/client" />

import type { Api } from '@shared/api'

declare global {
    interface ImportMetaEnv {
        /** `'tauri'` in the Tauri shell build (`vite.tauri.config.ts`); undefined in the Electron build. */
        readonly GIT_CANO_SHELL?: 'tauri'
    }

    interface Window {
        api: Api
    }
}

export {}
