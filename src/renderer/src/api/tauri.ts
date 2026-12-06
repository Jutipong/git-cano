/**
 * Tauri shell adapter: builds `window.api` from the shared `createApi` factory over Tauri's IPC, so the renderer runs unchanged on
 * both shells. Every request goes through one Rust command (`ipc`) carrying the same channel names and positional arguments as the
 * Electron handlers in `src/main/ipc/*`; events arrive as Tauri events whose payload is the positional argument array.
 */
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'

import { createApi, type ApiTransport } from '@shared/api'

/** Electron passes `undefined` through IPC as-is; JSON turns trailing `undefined`s into `null`, which Rust reads as "not given". */
function toArgs(args: unknown[]): unknown[] {
    return args.map(arg => (arg === undefined ? null : arg))
}

function toError(err: unknown): Error {
    if (err instanceof Error) return err
    return new Error(typeof err === 'string' ? err : JSON.stringify(err))
}

/**
 * Electron delivers a `GitImage`'s bytes as a `Uint8Array`; JSON brings them over as a plain number array, which `new Blob([...])`
 * would stringify. Restore the typed array so the renderer's blob URLs keep working.
 */
function reviveImage<T>(value: T): T {
    if (value && typeof value === 'object' && 'mime' in value && Array.isArray((value as { data?: unknown }).data)) {
        return { ...value, data: Uint8Array.from((value as unknown as { data: number[] }).data) }
    }
    return value
}

const transport: ApiTransport = {
    async invoke<T>(channel: string, ...args: unknown[]): Promise<T> {
        try {
            return reviveImage(await invoke<T>('ipc', { channel, args: toArgs(args) }))
        } catch (err) {
            throw toError(err)
        }
    },
    send(channel, ...args) {
        void invoke('ipc_send', { channel, args: toArgs(args) }).catch(() => {})
    },
    on(channel, listener) {
        let disposed = false
        let unlisten: (() => void) | null = null
        void listen<unknown[]>(channel, event => {
            const payload = Array.isArray(event.payload) ? event.payload : [event.payload]
            ;(listener as (...args: unknown[]) => void)(...payload)
        }).then(fn => {
            if (disposed) fn()
            else unlisten = fn
        })
        return () => {
            disposed = true
            unlisten?.()
        }
    },
    setZoomFactor(factor) {
        void getCurrentWebview()
            .setZoom(factor)
            .catch(() => {})
    },
}

export function installTauriApi(): void {
    window.api = createApi(transport)
}
