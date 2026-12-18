import { describe, expect, it } from 'vitest'

import { reorderTarget, type TabSpan } from '../../src/renderer/src/utils/tabDrag'

/** Tabs laid out side by side from x = 0 with the given widths and a gap between them. */
function spansOf(widths: number[], gap = 0): TabSpan[] {
    let left = 0
    return widths.map(width => {
        const span = { left, width }
        left += width + gap
        return span
    })
}

/** Apply a reorder the way the stores do: take the tab out, put it back at `to`. */
function moved<T>(items: T[], from: number, to: number): T[] {
    const next = [...items]
    const [item] = next.splice(from, 1)
    next.splice(to, 0, item)
    return next
}

describe('reorderTarget', () => {
    const equal = spansOf([100, 100, 100])

    it('moves in front of a tab from its left half and after it from its right half', () => {
        expect(reorderTarget(equal, 2, 10)).toBe(0)
        expect(reorderTarget(equal, 0, 290)).toBe(2)
        expect(reorderTarget(equal, 0, 210)).toBe(1)
        expect(reorderTarget(equal, 2, 90)).toBe(1)
    })

    it('stays put over the dragged tab, over its own side of a neighbour, and outside every tab', () => {
        expect(reorderTarget(equal, 1, 150)).toBeNull()
        expect(reorderTarget(equal, 0, 110)).toBeNull()
        expect(reorderTarget(equal, 2, 190)).toBeNull()
        expect(reorderTarget(spansOf([100, 100], 8), 0, 104)).toBeNull()
        expect(reorderTarget(equal, 0, 320)).toBeNull()
    })

    // Unequal widths used to swap a tab back and forth: after one move the pointer must not ask for another.
    it.each([
        { widths: [80, 200], from: 0, label: 'narrow tab dragged right past a wide one' },
        { widths: [200, 80], from: 0, label: 'wide tab dragged right past a narrow one' },
        { widths: [200, 80], from: 1, label: 'narrow tab dragged left past a wide one' },
        { widths: [80, 200], from: 1, label: 'wide tab dragged left past a narrow one' },
    ])('never swaps straight back: $label', ({ widths, from }) => {
        const total = widths[0] + widths[1]
        for (let x = 0; x < total; x++) {
            const to = reorderTarget(spansOf(widths), from, x)
            if (to === null) continue
            const after = moved(widths, from, to)
            expect(reorderTarget(spansOf(after), to, x)).toBeNull()
        }
    })
})
