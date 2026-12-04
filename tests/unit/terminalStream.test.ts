import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import type { TerminalData, TerminalExit } from '@shared/types'

type DataListener = (payload: TerminalData) => void
type ExitListener = (payload: TerminalExit) => void

/** Stands in for the preload bridge: records every IPC listener the module adds. */
function fakeApi() {
    const dataListeners: DataListener[] = []
    const exitListeners: ExitListener[] = []
    return {
        dataListeners,
        exitListeners,
        api: {
            onTerminalData: vi.fn((listener: DataListener) => {
                dataListeners.push(listener)
                return () => {}
            }),
            onTerminalExit: vi.fn((listener: ExitListener) => {
                exitListeners.push(listener)
                return () => {}
            }),
        },
        sendData(terminalId: string, data: string) {
            for (const listener of dataListeners) listener({ terminalId, repoPath: 'C:/repo', data })
        },
        sendExit(terminalId: string) {
            for (const listener of exitListeners) listener({ terminalId, repoPath: 'C:/repo', exitCode: 0 })
        },
    }
}

let bridge: ReturnType<typeof fakeApi>

/** The module keeps its routing table at module level, so every test gets a fresh copy. */
function loadStream() {
    vi.resetModules()
    return import('../../src/renderer/src/utils/terminalStream')
}

function handlers() {
    return { data: vi.fn<(data: string) => void>(), exit: vi.fn<() => void>() }
}

beforeEach(() => {
    bridge = fakeApi()
    vi.stubGlobal('window', { api: bridge.api })
})

afterEach(() => {
    vi.unstubAllGlobals()
})

describe('subscribeTerminal', () => {
    it('adds one IPC listener per channel however many views subscribe', async () => {
        const { subscribeTerminal } = await loadStream()
        for (let index = 0; index < 12; index++) subscribeTerminal(`t${index}`, handlers())
        expect(bridge.api.onTerminalData).toHaveBeenCalledTimes(1)
        expect(bridge.api.onTerminalExit).toHaveBeenCalledTimes(1)
    })

    it('adds no IPC listener before the first view subscribes', async () => {
        await loadStream()
        expect(bridge.api.onTerminalData).not.toHaveBeenCalled()
        expect(bridge.api.onTerminalExit).not.toHaveBeenCalled()
    })

    it('routes each chunk only to the view of its terminal id', async () => {
        const { subscribeTerminal } = await loadStream()
        const first = handlers()
        const second = handlers()
        subscribeTerminal('t1', first)
        subscribeTerminal('t2', second)

        bridge.sendData('t1', 'hello')
        bridge.sendData('t2', 'world')
        bridge.sendData('t9', 'nobody')

        expect(first.data.mock.calls).toEqual([['hello']])
        expect(second.data.mock.calls).toEqual([['world']])
    })

    it('keeps the chunk order of one shell', async () => {
        const { subscribeTerminal } = await loadStream()
        const view = handlers()
        subscribeTerminal('t1', view)
        for (const chunk of ['a', 'b', 'c']) bridge.sendData('t1', chunk)
        expect(view.data.mock.calls.map(call => call[0])).toEqual(['a', 'b', 'c'])
    })

    it('routes an exit only to the view of that shell', async () => {
        const { subscribeTerminal } = await loadStream()
        const first = handlers()
        const second = handlers()
        subscribeTerminal('t1', first)
        subscribeTerminal('t2', second)

        bridge.sendExit('t2')

        expect(first.exit).not.toHaveBeenCalled()
        expect(second.exit).toHaveBeenCalledTimes(1)
    })

    it('feeds both copies of a view that overlap while it remounts', async () => {
        const { subscribeTerminal } = await loadStream()
        const oldView = handlers()
        const newView = handlers()
        const unsubscribeOld = subscribeTerminal('t1', oldView)
        subscribeTerminal('t1', newView)

        bridge.sendData('t1', 'both')
        expect(oldView.data).toHaveBeenCalledWith('both')
        expect(newView.data).toHaveBeenCalledWith('both')

        // The old copy unmounting must not cut the new one off.
        unsubscribeOld()
        bridge.sendData('t1', 'new only')
        expect(oldView.data).toHaveBeenCalledTimes(1)
        expect(newView.data).toHaveBeenLastCalledWith('new only')
    })

    it('stops delivering to a view once it unsubscribes, and tolerates a second unsubscribe', async () => {
        const { subscribeTerminal } = await loadStream()
        const view = handlers()
        const unsubscribe = subscribeTerminal('t1', view)
        unsubscribe()
        unsubscribe()

        bridge.sendData('t1', 'late')
        bridge.sendExit('t1')

        expect(view.data).not.toHaveBeenCalled()
        expect(view.exit).not.toHaveBeenCalled()
    })

    it('reuses the same IPC listener for a view that subscribes again after every view left', async () => {
        const { subscribeTerminal } = await loadStream()
        subscribeTerminal('t1', handlers())()
        const view = handlers()
        subscribeTerminal('t1', view)

        bridge.sendData('t1', 'again')

        expect(bridge.api.onTerminalData).toHaveBeenCalledTimes(1)
        expect(view.data).toHaveBeenCalledWith('again')
    })
})
