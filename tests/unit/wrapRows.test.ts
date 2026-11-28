import { describe, expect, it } from 'vitest'

import { wrappedRows, type WrapMetrics } from '../../src/renderer/src/utils/wrapRows'

// 10 cells of 8px per row; wide characters measure as two cells, combining marks ride inside their cluster.
const metrics = (width = 80): WrapMetrics => ({
    cell: 8,
    width,
    tabSize: 4,
    measure: cluster => ([...cluster].some(ch => ch.charCodeAt(0) >= 0x3000) ? 16 : 8),
})

describe('wrappedRows', () => {
    it('counts one row for empty or fitting lines', () => {
        expect(wrappedRows('', metrics())).toBe(1)
        expect(wrappedRows('0123456789', metrics())).toBe(1)
    })

    it('fills each row with whole cells for printable ASCII', () => {
        expect(wrappedRows('01234567890', metrics())).toBe(2)
        expect(wrappedRows('x'.repeat(30), metrics())).toBe(3)
        expect(wrappedRows('x'.repeat(31), metrics())).toBe(4)
        // A fractional column width still holds only whole cells.
        expect(wrappedRows('x'.repeat(10), metrics(79.5))).toBe(2)
    })

    it('advances tabs to the next stop', () => {
        // "\t" takes 4 cells, so "\t\tab" is 10 cells and fits; one more character wraps.
        expect(wrappedRows('\t\tab', metrics())).toBe(1)
        expect(wrappedRows('\t\tabc', metrics())).toBe(2)
    })

    it('measures wide and combined clusters as units', () => {
        // Five wide characters fill one row exactly; the sixth wraps.
        expect(wrappedRows('漢字漢字漢', metrics())).toBe(1)
        expect(wrappedRows('漢字漢字漢字', metrics())).toBe(2)
        // Thai base + tone mark is one cluster of one cell: ten of them still fit.
        expect(wrappedRows('ที่'.repeat(5) + 'ก'.repeat(5), metrics())).toBe(1)
    })

    it('treats a missing width as unwrapped', () => {
        expect(wrappedRows('x'.repeat(500), metrics(0))).toBe(1)
    })
})
