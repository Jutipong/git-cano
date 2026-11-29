import { describe, expect, it } from 'vitest'

import { blockArtBackground, blockArtRects, fullBlockCells, verticalRuleRun } from '../../src/renderer/src/utils/terminalBars'

describe('fullBlockCells', () => {
    it('counts the filled cells of a meter run', () => {
        expect(fullBlockCells('████░░░')).toBe(4)
        expect(fullBlockCells('████████████████████░░░░░░░░░░░')).toBe(20)
        expect(fullBlockCells('██')).toBe(2)
        expect(fullBlockCells('█')).toBe(1)
    })

    it('rejects spans that are not a fill plus optional track', () => {
        expect(fullBlockCells('')).toBe(0)
        expect(fullBlockCells('░░░')).toBe(0)
        expect(fullBlockCells('Total ███')).toBe(0)
        expect(fullBlockCells('██x░░')).toBe(0)
        expect(fullBlockCells('██ ░░')).toBe(0)
        expect(fullBlockCells('สวัสดี')).toBe(0)
    })
})

describe('verticalRuleRun', () => {
    it('classifies the solid vertical rules by stroke weight', () => {
        expect(verticalRuleRun('│')).toEqual({ kind: 'light', part: 'full', cells: 1 })
        expect(verticalRuleRun('││││')).toEqual({ kind: 'light', part: 'full', cells: 4 })
        expect(verticalRuleRun('┃')).toEqual({ kind: 'heavy', part: 'full', cells: 1 })
        expect(verticalRuleRun('┃┃┃┃┃')).toEqual({ kind: 'heavy', part: 'full', cells: 5 })
    })

    it('recognises the half-cell caps a rail ends on', () => {
        expect(verticalRuleRun('╵')).toEqual({ kind: 'light', part: 'top', cells: 1 })
        expect(verticalRuleRun('╹')).toEqual({ kind: 'heavy', part: 'top', cells: 1 })
        expect(verticalRuleRun('╷')).toEqual({ kind: 'light', part: 'bottom', cells: 1 })
        expect(verticalRuleRun('╻')).toEqual({ kind: 'heavy', part: 'bottom', cells: 1 })
    })

    it('keeps a gutter padded with same-colour blanks on the rule cells only', () => {
        expect(verticalRuleRun('┃   ')).toEqual({ kind: 'heavy', part: 'full', cells: 1 })
        expect(verticalRuleRun('││    ')).toEqual({ kind: 'light', part: 'full', cells: 2 })
        expect(verticalRuleRun('╹  ')).toEqual({ kind: 'heavy', part: 'top', cells: 1 })
    })

    it('leaves dashed, double and mixed rules alone', () => {
        expect(verticalRuleRun('')).toBeNull()
        expect(verticalRuleRun('┆┆')).toBeNull()
        expect(verticalRuleRun('┇┇')).toBeNull()
        expect(verticalRuleRun('┊┋')).toBeNull()
        expect(verticalRuleRun('║')).toBeNull()
        expect(verticalRuleRun('│┃')).toBeNull()
        expect(verticalRuleRun('│ text')).toBeNull()
        expect(verticalRuleRun('  ┃')).toBeNull()
        expect(verticalRuleRun('╹╹')).toBeNull()
        expect(verticalRuleRun('╹ x')).toBeNull()
        expect(verticalRuleRun('▌')).toBeNull()
        expect(verticalRuleRun('█')).toBeNull()
        expect(verticalRuleRun('สวัสดี')).toBeNull()
    })
})

describe('blockArtRects', () => {
    it('merges the fill into seamless rectangles, full height where both halves are filled', () => {
        // Claude Code's logo, top row: `▐` right half, `▛` all but lower-right, `███`, `▜` all but lower-left, `▌` left half.
        expect(blockArtRects(' ▐▛███▜▌')).toEqual([
            { x: 3, width: 2, part: 'full' },
            { x: 5, width: 1, part: 'top' },
            { x: 6, width: 6, part: 'full' },
            { x: 12, width: 1, part: 'top' },
            { x: 13, width: 2, part: 'full' },
        ])
        expect(blockArtRects('  ▘▘ ▝▝')).toEqual([
            { x: 4, width: 1, part: 'top' },
            { x: 6, width: 1, part: 'top' },
            { x: 11, width: 1, part: 'top' },
            { x: 13, width: 1, part: 'top' },
        ])
        expect(blockArtRects('▄▖')).toEqual([{ x: 0, width: 3, part: 'bottom' }])
    })

    it('leaves spans the bar and meter passes own, and anything that is not pure block art', () => {
        expect(blockArtRects('▀▀▀▀')).toBeNull()
        expect(blockArtRects('████')).toBeNull()
        expect(blockArtRects('   ')).toBeNull()
        expect(blockArtRects('▐▛ Claude')).toBeNull()
        expect(blockArtRects('▙░')).toBeNull()
        expect(blockArtRects('สวัสดี')).toBeNull()
    })
})

describe('blockArtBackground', () => {
    it('paints each part as one hard-stop gradient in percent of the span box', () => {
        // `▛` alone: the left half-column is full height, the right one only the top half.
        expect(
            blockArtBackground(
                [
                    { x: 0, width: 1, part: 'full' },
                    { x: 1, width: 1, part: 'top' },
                ],
                1
            )
        ).toEqual({
            image:
                'linear-gradient(90deg, transparent 0%, currentColor 0% 50%, transparent 50%), ' +
                'linear-gradient(90deg, transparent 50%, currentColor 50% 100%, transparent 100%)',
            size: '100% 100%, 100% 50%',
            position: '0 0, 0 0',
        })
    })

    it('chains several rectangles in one part and skips empty parts', () => {
        // `▘ ▝` over three cells: two quarters on top, nothing else.
        expect(
            blockArtBackground(
                [
                    { x: 0, width: 1, part: 'top' },
                    { x: 5, width: 1, part: 'top' },
                ],
                3
            )
        ).toEqual({
            image:
                'linear-gradient(90deg, transparent 0%, currentColor 0% 16.6667%, transparent 16.6667%, ' +
                'transparent 83.3333%, currentColor 83.3333% 100%, transparent 100%)',
            size: '100% 50%',
            position: '0 0',
        })
        expect(blockArtBackground([{ x: 0, width: 2, part: 'bottom' }], 1).position).toBe('0 100%')
    })
})
