import { describe, expect, it } from 'vitest'

import { describeResultCommit, previewRebase, type RebasePlanRow } from '../../src/renderer/src/utils/rebaseResult'

import type { RebaseCommand } from '../../src/shared/types'

function row(command: RebaseCommand, shortHash: string, subject = `msg ${shortHash}`, message = subject): RebasePlanRow {
    return { command, shortHash, subject, message }
}

describe('previewRebase', () => {
    it('folds squash/fixup into the commit above and drops dropped rows, newest first', () => {
        const result = previewRebase([
            row('pick', 'a'),
            row('reword', 'b', 'old', 'new title'),
            row('squash', 'c'),
            row('fixup', 'd'),
            row('edit', 'e'),
            row('drop', 'f'),
        ])
        expect(result.orphanFold).toBe(false)
        expect(result.commits.map(c => [c.key, c.subject, c.count, c.reworded, c.pauses])).toEqual([
            ['e', 'msg e', 1, false, true],
            ['b', 'new title', 3, true, false],
            ['a', 'msg a', 1, false, false],
        ])
    })

    it('flags a squash with no kept commit above it', () => {
        const result = previewRebase([row('drop', 'a'), row('fixup', 'b'), row('pick', 'c')])
        expect(result.orphanFold).toBe(true)
        expect(result.commits.map(c => c.key)).toEqual(['c'])
    })
})

describe('describeResultCommit', () => {
    it('describes untouched, folded, reworded and paused commits', () => {
        expect(describeResultCommit({ key: 'a1', subject: '', count: 1, reworded: false, pauses: false })).toBe('a1 · unchanged')
        expect(describeResultCommit({ key: 'a1', subject: '', count: 3, reworded: true, pauses: false })).toBe('3 commits → 1 · new message')
        expect(describeResultCommit({ key: 'a1', subject: '', count: 1, reworded: false, pauses: true })).toBe('a1 · pauses to amend')
    })
})
