import { createPinia, setActivePinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'

import type { CommitDetails, CommitNode } from '@shared/types'

/** A `commitDetails` request the test answers by hand, so it can change the selection while git is still busy. */
interface PendingRequest {
    hash: string
    resolve: (details: CommitDetails) => void
    reject: (error: Error) => void
}

let requests: PendingRequest[]

function details(hash: string): CommitDetails {
    return {
        hash,
        message: `subject ${hash}\n`,
        author: 'Ada',
        email: 'ada@example.com',
        date: '2026-01-01T00:00:00Z',
        parents: [],
        files: [{ path: `${hash}.ts`, status: 'M', additions: 1, deletions: 0 }],
    }
}

function commit(hash: string): CommitNode {
    return { hash, shortHash: hash, parents: [], author: 'Ada', date: '', subject: hash, refs: [], lane: 0 }
}

/** Lets the store's watcher and the awaited IPC continuation run. */
async function settle() {
    // oxlint-disable no-await-in-loop -- each tick lets the next queued continuation run
    for (let i = 0; i < 5; i++) {
        await nextTick()
        await Promise.resolve()
    }
    // oxlint-enable no-await-in-loop
}

async function loadStore() {
    vi.resetModules()
    const { useRepoStore } = await import('../../src/renderer/src/stores/repo')
    return useRepoStore()
}

function filePaths(store: { commitFiles: { path: string }[] }) {
    return store.commitFiles.map(file => file.path)
}

beforeEach(() => {
    requests = []
    setActivePinia(createPinia())
    vi.stubGlobal('window', {
        api: {
            commitDetails: vi.fn(
                (hash: string) => new Promise<CommitDetails>((resolve, reject) => requests.push({ hash, resolve, reject }))
            ),
        },
    })
    vi.stubGlobal('localStorage', { getItem: () => null, setItem: () => {}, removeItem: () => {} })
})

afterEach(() => {
    vi.unstubAllGlobals()
})

describe('commit details loading', () => {
    it('shows the selected commit once git answers', async () => {
        const store = await loadStore()
        store.selectedCommit = commit('a')
        await settle()
        expect(store.loadingCommitDetails).toBe(true)
        expect(requests.map(r => r.hash)).toEqual(['a'])

        requests[0].resolve(details('a'))
        await settle()
        expect(store.loadingCommitDetails).toBe(false)
        expect(filePaths(store)).toEqual(['a.ts'])
        expect(store.commitMessage).toBe('subject a')
    })

    it('reuses cached details when a commit is selected again — no second request', async () => {
        const store = await loadStore()
        store.selectedCommit = commit('a')
        await settle()
        requests[0].resolve(details('a'))
        await settle()
        store.selectedCommit = commit('b')
        await settle()
        requests[1].resolve(details('b'))
        await settle()

        store.selectedCommit = commit('a')
        await nextTick()
        expect(store.loadingCommitDetails).toBe(false)
        expect(filePaths(store)).toEqual(['a.ts'])
        expect(requests).toHaveLength(2)
    })

    it('keeps one request in flight and jumps to the latest selection, skipping the rows in between', async () => {
        const store = await loadStore()
        store.selectedCommit = commit('a')
        await settle()
        store.selectedCommit = commit('b')
        await settle()
        store.selectedCommit = commit('c')
        await settle()
        expect(requests.map(r => r.hash)).toEqual(['a'])
        expect(store.loadingCommitDetails).toBe(true)
        expect(filePaths(store)).toEqual([])

        requests[0].resolve(details('a'))
        await settle()
        expect(requests.map(r => r.hash)).toEqual(['a', 'c'])
        // `a` is no longer selected, so its answer is cached but not shown.
        expect(filePaths(store)).toEqual([])
        expect(store.loadingCommitDetails).toBe(true)

        requests[1].resolve(details('c'))
        await settle()
        expect(filePaths(store)).toEqual(['c.ts'])
        expect(store.loadingCommitDetails).toBe(false)

        // `a` was cached on the way, even though it was never shown.
        store.selectedCommit = commit('a')
        await nextTick()
        expect(filePaths(store)).toEqual(['a.ts'])
        expect(requests).toHaveLength(2)
    })

    it('shows a cached commit picked while another request is still running', async () => {
        const store = await loadStore()
        store.selectedCommit = commit('a')
        await settle()
        requests[0].resolve(details('a'))
        await settle()
        store.selectedCommit = commit('b')
        await settle()

        store.selectedCommit = commit('a')
        await nextTick()
        expect(filePaths(store)).toEqual(['a.ts'])
        expect(store.loadingCommitDetails).toBe(false)

        requests[1].resolve(details('b'))
        await settle()
        expect(filePaths(store)).toEqual(['a.ts'])
        expect(store.loadingCommitDetails).toBe(false)
    })

    it('stops loading when the request fails, and retries on the next selection', async () => {
        const store = await loadStore()
        store.selectedCommit = commit('a')
        await settle()
        requests[0].reject(new Error('fatal: bad object'))
        await settle()
        expect(store.loadingCommitDetails).toBe(false)
        expect(filePaths(store)).toEqual([])

        store.selectedCommit = null
        await settle()
        store.selectedCommit = commit('a')
        await settle()
        expect(requests.map(r => r.hash)).toEqual(['a', 'a'])
    })

    it('clears the panel when the selection is cleared mid-request', async () => {
        const store = await loadStore()
        store.selectedCommit = commit('a')
        await settle()
        store.selectedCommit = null
        await settle()
        requests[0].resolve(details('a'))
        await settle()
        expect(filePaths(store)).toEqual([])
        expect(store.loadingCommitDetails).toBe(false)
        expect(requests).toHaveLength(1)
    })
})
