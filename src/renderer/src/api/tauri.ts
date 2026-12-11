/**
 * Tauri shell adapter: builds `window.api` from the shared `createApi` factory over Tauri's IPC, so the renderer runs unchanged on
 * both shells. Every request goes through one Rust command (`ipc`) carrying the same channel names and positional arguments as the
 * Electron handlers in `src/main/ipc/*`; events arrive as Tauri events whose payload is the positional argument array.
 */
import { Channel, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'

import { createApi, type ApiTransport } from '@shared/api'

import { setNativeFontSource, type NativeFontFace } from '../utils/nativeFonts'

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

/**
 * Terminal output arrives on one `Channel` (`terminal_subscribe` in `src-tauri/src/ipc/terminal.rs`) instead of Tauri events: an
 * event is a script with the payload inlined, which a long output burst turns into gigabytes of script garbage in WebView2.
 */
const TERMINAL_EVENTS = new Set(['terminal:data', 'terminal:exit'])
const terminalListeners = new Map<string, Set<(...args: unknown[]) => void>>()
let terminalChannel: Channel<{ event: string; payload: unknown[] }> | null = null

function onTerminalEvent(channel: string, listener: (...args: unknown[]) => void): () => void {
    if (!terminalChannel) {
        terminalChannel = new Channel(message => {
            for (const each of terminalListeners.get(message.event) ?? []) each(...message.payload)
        })
        void invoke('terminal_subscribe', { channel: terminalChannel }).catch(() => {})
    }
    const set = terminalListeners.get(channel) ?? new Set()
    set.add(listener)
    terminalListeners.set(channel, set)
    return () => set.delete(listener)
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
        if (TERMINAL_EVENTS.has(channel)) return onTerminalEvent(channel, listener as (...args: unknown[]) => void)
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

/**
 * E2E bridge transport (`?bridge=<port>`): the same channels over the backend's test WebSocket (`src-tauri/src/bridge.rs`, cargo
 * feature `e2e`), so Playwright can render this bundle in its own WebKit page and still drive the real Rust backend. Requests made
 * before the socket opens are queued.
 */
function bridgeTransport(port: string): ApiTransport {
    const socket = new WebSocket(`ws://127.0.0.1:${port}`)
    const open = new Promise<void>(resolve => socket.addEventListener('open', () => resolve(), { once: true }))
    const pending = new Map<number, { resolve: (value: unknown) => void; reject: (err: Error) => void }>()
    const listeners = new Map<string, Set<(...args: unknown[]) => void>>()
    let nextId = 1
    socket.addEventListener('message', message => {
        const data = JSON.parse(String(message.data)) as { id?: number; ok?: unknown; error?: string; event?: string; payload?: unknown }
        if (data.event) {
            const payload = Array.isArray(data.payload) ? data.payload : [data.payload]
            for (const listener of listeners.get(data.event) ?? []) listener(...payload)
            return
        }
        const call = data.id === undefined ? undefined : pending.get(data.id)
        if (!call || data.id === undefined) return
        pending.delete(data.id)
        if (data.error !== undefined) call.reject(new Error(data.error))
        else call.resolve(data.ok ?? null)
    })
    const post = async (body: Record<string, unknown>) => {
        await open
        socket.send(JSON.stringify(body))
    }
    return {
        invoke<T>(channel: string, ...args: unknown[]): Promise<T> {
            const id = nextId++
            return new Promise<T>((resolve, reject) => {
                pending.set(id, { resolve: value => resolve(reviveImage(value as T)), reject })
                void post({ id, channel, args: toArgs(args) })
            })
        },
        send(channel, ...args) {
            void post({ channel, args: toArgs(args), send: true })
        },
        on(channel, listener) {
            const set = listeners.get(channel) ?? new Set()
            set.add(listener as (...args: unknown[]) => void)
            listeners.set(channel, set)
            return () => set.delete(listener as (...args: unknown[]) => void)
        },
        // Page zoom is a native webview feature — nothing to do in a plain browser page.
        setZoomFactor: () => undefined,
    }
}

export function installTauriApi(): void {
    const bridgePort = new URLSearchParams(location.search).get('bridge')
    window.api = createApi(bridgePort ? bridgeTransport(bridgePort) : transport)
    // WKWebView hides user-installed fonts; the backend reads them instead (`src-tauri/src/fonts.rs`). Not over the e2e bridge, whose
    // page is a plain WebKit tab.
    if (!bridgePort) {
        setNativeFontSource({
            families: () => invoke<string[]>('font_families'),
            faces: family => invoke<NativeFontFace[]>('font_faces', { family }),
            // The bytes arrive as a JSON number array; `FontFace` only takes a buffer.
            file: async id => {
                const data = await invoke<ArrayBuffer | number[]>('font_file', { id })
                return data instanceof ArrayBuffer ? data : Uint8Array.from(data).buffer
            },
        })
    }
}
