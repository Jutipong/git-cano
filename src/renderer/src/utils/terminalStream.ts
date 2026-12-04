import type { TerminalData, TerminalExit } from '@shared/types'

/** What one mounted view wants to hear about its own shell. */
export interface TerminalStreamHandlers {
    data(data: string): void
    exit(): void
}

/**
 * Every pty's output arrives on one IPC channel. Each `TerminalView` used to add its own `ipcRenderer` listener and drop the chunks of
 * other shells, so every chunk ran through every view, and past ten views (three repos with four tabs) Electron logged a
 * MaxListenersExceededWarning. One listener per channel now routes each chunk straight to its terminal id. A Set per id, not a single
 * slot: a view that remounts can briefly overlap its old copy, and both must keep receiving — like the per-view listeners did.
 */
const handlersById = new Map<string, Set<TerminalStreamHandlers>>()
let listening = false

function listen() {
    if (listening) return
    listening = true
    window.api.onTerminalData((payload: TerminalData) => {
        for (const handlers of handlersById.get(payload.terminalId) ?? []) handlers.data(payload.data)
    })
    window.api.onTerminalExit((payload: TerminalExit) => {
        for (const handlers of handlersById.get(payload.terminalId) ?? []) handlers.exit()
    })
}

/** Subscribes one view to its shell's output and exit. Returns the unsubscribe call for unmount. */
export function subscribeTerminal(terminalId: string, handlers: TerminalStreamHandlers): () => void {
    listen()
    let set = handlersById.get(terminalId)
    if (!set) {
        set = new Set()
        handlersById.set(terminalId, set)
    }
    set.add(handlers)
    return () => {
        const current = handlersById.get(terminalId)
        if (!current) return
        current.delete(handlers)
        if (!current.size) handlersById.delete(terminalId)
    }
}
