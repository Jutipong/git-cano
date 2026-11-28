import { describe, expect, it } from 'vitest'

import { buildComparePlan, buildSplitPlan, compareRowAt, compareSideOffset, splitRowAt } from '../../src/renderer/src/utils/diffPlan'

import type { DiffLine } from '../../src/shared/types'

/**
 * Reference implementation of the split-view row mapping — deliberately a second, simple version of the algorithm. The parity fuzz below
 * locks the segment-plan version to it, including the intentional behavior change where meta rows render as separators (they used to be
 * skipped).
 */
function referenceRows(lines: DiffLine[]): { left?: DiffLine; right?: DiffLine; hunkHeader?: DiffLine; change?: number }[] {
    const rows: { left?: DiffLine; right?: DiffLine; hunkHeader?: DiffLine; change?: number }[] = []
    let change = 0
    let inChange = false
    let i = 0
    while (i < lines.length) {
        const current = lines[i]!
        if (current.type === 'meta') {
            rows.push({ hunkHeader: current })
            i++
            continue
        }
        if (current.type === 'hunk') {
            rows.push({ hunkHeader: current })
            inChange = false
            i++
            continue
        }
        if (current.type !== 'del') {
            if (current.type === 'add') {
                rows.push({ right: current, change: inChange ? undefined : change++ })
                inChange = true
                i++
                continue
            }
            const ctx = current.type === 'ctx' ? current : undefined
            rows.push({ left: ctx, right: ctx })
            inChange = false
            i++
            continue
        }
        const dels: DiffLine[] = []
        while (i < lines.length && lines[i]!.type === 'del') dels.push(lines[i++]!)
        const adds: DiffLine[] = []
        while (i < lines.length && lines[i]!.type === 'add') adds.push(lines[i++]!)
        const at = (arr: DiffLine[], index: number): DiffLine | undefined => (index >= 0 && index < arr.length ? arr[index] : undefined)
        for (let p = 0; p < Math.max(dels.length, adds.length); p++) {
            const row: { left?: DiffLine; right?: DiffLine; change?: number } = {
                left: at(dels, p),
                right: at(adds, p),
            }
            if (!inChange) {
                row.change = change++
                inChange = true
            }
            rows.push(row)
        }
    }
    return rows
}

function mulberry32(seed: number) {
    return () => {
        seed |= 0
        seed = (seed + 0x6d2b79f5) | 0
        let t = Math.imul(seed ^ (seed >>> 15), 1 | seed)
        t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296
    }
}

const TYPES: DiffLine['type'][] = ['ctx', 'add', 'del', 'hunk', 'meta']

describe('split plan parity', () => {
    it('matches the reference row mapping on random diffs', () => {
        const random = mulberry32(12345)
        for (let iteration = 0; iteration < 400; iteration++) {
            const length = Math.floor(random() * 40)
            const lines: DiffLine[] = []
            for (let k = 0; k < length; k++) {
                const type = TYPES[Math.floor(random() * TYPES.length)]!
                lines.push({ type, text: `${type}-${k}`, oldNo: k, newNo: k })
            }

            const expected = referenceRows(lines)
            const plan = buildSplitPlan(lines)
            expect(plan.totalRows).toBe(expected.length)

            for (let row = 0; row < expected.length; row++) {
                const got = splitRowAt(plan, row)
                const want = expected[row]!
                expect({
                    left: got.left,
                    right: got.right,
                    hunkHeader: got.hunkHeader,
                    change: got.change,
                }).toEqual({ left: want.left, right: want.right, hunkHeader: want.hunkHeader, change: want.change })
            }

            // lineRows must point at the first row where the line appears on either side.
            for (let index = 0; index < lines.length; index++) {
                const source = lines[index]!
                if (source.type === 'hunk' || source.type === 'meta') {
                    expect(plan.lineRows[index]).toBe(-1)
                    continue
                }
                const firstRow = expected.findIndex(row => row.left === source || row.right === source)
                expect(plan.lineRows[index]).toBe(firstRow)
            }

            // changeRows lists exactly the rows carrying a change number.
            const expectedChangeRows = expected.flatMap((row, index) => (row.change !== undefined ? [index] : []))
            expect(plan.changeRows).toEqual(expectedChangeRows)
        }
    })

    it('pads the shorter side of an uneven change block', () => {
        const lines: DiffLine[] = [
            { type: 'del', text: '-a', oldNo: 1, newNo: null },
            { type: 'add', text: '+b', oldNo: null, newNo: 1 },
            { type: 'add', text: '+c', oldNo: null, newNo: 2 },
        ]
        const plan = buildSplitPlan(lines)
        expect(plan.totalRows).toBe(2)
        // Rows pair from the top, so the extra addition sits below the paired row with an empty left cell.
        expect(splitRowAt(plan, 0)).toMatchObject({ left: lines[0], right: lines[1], change: 0 })
        expect(splitRowAt(plan, 1)).toMatchObject({ left: undefined, right: lines[2], change: undefined })
        expect(plan.lineRows[0]).toBe(0)
        expect(plan.lineRows[1]).toBe(0)
        expect(plan.lineRows[2]).toBe(1)
    })
})

describe('compare plan', () => {
    function randomLines(random: () => number): DiffLine[] {
        const length = Math.floor(random() * 40)
        const lines: DiffLine[] = []
        for (let k = 0; k < length; k++) {
            const type = TYPES[Math.floor(random() * TYPES.length)]!
            lines.push({ type, text: `${type}-${k}`, oldNo: k, newNo: k })
        }
        return lines
    }

    it('lists each side as its own lines in order, without padding rows', () => {
        const random = mulberry32(777)
        for (let iteration = 0; iteration < 400; iteration++) {
            const lines = randomLines(random)
            const plan = buildSplitPlan(lines)
            const compare = buildComparePlan(plan)
            const count = plan.segments.length
            for (const [side, prefix, hidden] of [
                ['left', compare.left, 'add'],
                ['right', compare.right, 'del'],
            ] as const) {
                const expected = lines.map((line, index) => ({ line, index })).filter(({ line }) => line.type !== hidden)
                expect(prefix[count] ?? 0).toBe(expected.length)
                for (let row = 0; row < expected.length; row++) {
                    const got = compareRowAt(plan, prefix, side, row)
                    const want = expected[row]!
                    if (want.line.type === 'hunk' || want.line.type === 'meta') {
                        expect(got.hunkHeader).toBe(want.line)
                    } else {
                        expect(got.line).toBe(want.line)
                        expect(got.index).toBe(want.index)
                    }
                }
            }
        }
    })

    it('maps the shared scroll row to each side monotonically, end to end', () => {
        const random = mulberry32(4242)
        for (let iteration = 0; iteration < 200; iteration++) {
            const plan = buildSplitPlan(randomLines(random))
            const compare = buildComparePlan(plan)
            const count = plan.segments.length
            for (const prefix of [compare.left, compare.right]) {
                expect(compareSideOffset(plan.prefix, prefix, 0)).toBe(0)
                expect(compareSideOffset(plan.prefix, prefix, plan.totalRows)).toBe(prefix[count] ?? 0)
                let previous = 0
                for (let row = 0; row <= plan.totalRows; row += 0.25) {
                    const offset = compareSideOffset(plan.prefix, prefix, row)
                    expect(offset).toBeGreaterThanOrEqual(previous)
                    previous = offset
                }
                // Every segment boundary lands exactly on the side's own boundary.
                for (let s = 0; s < count; s++) expect(compareSideOffset(plan.prefix, prefix, plan.prefix[s]!)).toBe(prefix[s])
            }
        }
    })
})
