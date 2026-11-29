/**
 * Terminal bar/rule detection — pure string logic so it stays unit-testable (see `tests/unit/terminalBars.test.ts`). The caller lives in
 * `TerminalView.vue` (`markBars`).
 */

/** U+2588 FULL BLOCK — filled meter cells. */
const FULL_BLOCK = '\u2588'
/** U+2591 LIGHT SHADE — the track the sys-status meters draw after the filled cells. */
const LIGHT_SHADE = '\u2591'
/** U+2502 / U+2503 BOX DRAWINGS LIGHT / HEAVY VERTICAL — the solid rails a TUI stacks per row. */
const LIGHT_VERTICAL = '\u2502'
const HEAVY_VERTICAL = '\u2503'
/** U+2575 / U+2579 (up) and U+2577 / U+257B (down): the half-cell caps a rail ends on (`╹` = heavy up). */
const LIGHT_UP = '\u2575'
const HEAVY_UP = '\u2579'
const LIGHT_DOWN = '\u2577'
const HEAVY_DOWN = '\u257b'
/** Trailing blanks are inside the same SGR run whenever a TUI pads its gutter (`┃ ` on a blank line). */
const LIGHT_VERTICAL_RUN = new RegExp(`^(${LIGHT_VERTICAL}+) *$`)
const HEAVY_VERTICAL_RUN = new RegExp(`^(${HEAVY_VERTICAL}+) *$`)
const LIGHT_UP_CAP = new RegExp(`^${LIGHT_UP} *$`)
const HEAVY_UP_CAP = new RegExp(`^${HEAVY_UP} *$`)
const LIGHT_DOWN_CAP = new RegExp(`^${LIGHT_DOWN} *$`)
const HEAVY_DOWN_CAP = new RegExp(`^${HEAVY_DOWN} *$`)

const METER_RUN = new RegExp(`^(${FULL_BLOCK}+)${LIGHT_SHADE}*$`)

/**
 * Cells covered by a leading run of `█` when the span is exactly a meter: filled blocks followed by an optional `░` track (`████░░░`).
 * Returns 0 for anything else — a scrollbar cell, the wordmark, Thai text — so the caller never paints over arbitrary content.
 */
export function fullBlockCells(text: string): number {
    const match = METER_RUN.exec(text)
    return match ? match[1].length : 0
}

/** Stroke weight of a vertical box-drawing run — picks the stripe width in `modern-ui.css`. */
export type VerticalRuleKind = 'light' | 'heavy'

/** How much of the cell the rule fills: a rail cell, or the half-cell cap a rail ends on. */
export type VerticalRulePart = 'full' | 'top' | 'bottom'

/** A solid vertical rule: its stroke weight, which part of the cell it fills, and its cell count. */
export interface VerticalRuleRun {
    kind: VerticalRuleKind
    part: VerticalRulePart
    cells: number
}

/**
 * The solid vertical rule a span starts with (`│`/`┃` runs or the `╵ ╹ ╷ ╻` end caps, optionally padded with blanks), else null. `cells`
 * counts only the rule cells, so a padded gutter (`┃ `) is not painted over.
 *
 * Only the solid verticals and their half-cell caps qualify: the dashed variants (`┆ ┇ ┊ ┋ ╎ ╏`) are dashed on purpose and the double ones
 * (`║`) have two strokes, so painting a solid centred stripe over their cells would erase the shape they are meant to draw. A rule that
 * follows other text never matches — the stripe would land on the wrong cell.
 */
export function verticalRuleRun(text: string): VerticalRuleRun | null {
    const light = LIGHT_VERTICAL_RUN.exec(text)
    if (light) return { kind: 'light', part: 'full', cells: light[1].length }
    const heavy = HEAVY_VERTICAL_RUN.exec(text)
    if (heavy) return { kind: 'heavy', part: 'full', cells: heavy[1].length }
    if (LIGHT_UP_CAP.test(text)) return { kind: 'light', part: 'top', cells: 1 }
    if (HEAVY_UP_CAP.test(text)) return { kind: 'heavy', part: 'top', cells: 1 }
    if (LIGHT_DOWN_CAP.test(text)) return { kind: 'light', part: 'bottom', cells: 1 }
    if (HEAVY_DOWN_CAP.test(text)) return { kind: 'heavy', part: 'bottom', cells: 1 }
    return null
}

/** Quarters of a cell a block-element glyph fills, as bits — the vocabulary every glyph below is built from. */
const UPPER_LEFT = 1
const UPPER_RIGHT = 2
const LOWER_LEFT = 4
const LOWER_RIGHT = 8

/**
 * Block elements that are exactly a set of cell quarters (U+2580 `▀`, U+2584 `▄`, U+2588 `█`, U+258C `▌`, U+2590 `▐`, U+2596–U+259F
 * `▖▗▘▙▚▛▜▝▞▟`), plus the blank. The eighth blocks (`▁▂▃`, `▏▎▍`) and the shades (`░▒▓`) are not quarters and are left out on purpose.
 */
const QUADRANT_BITS: ReadonlyMap<string, number> = new Map([
    [' ', 0],
    ['▀', UPPER_LEFT | UPPER_RIGHT],
    ['▄', LOWER_LEFT | LOWER_RIGHT],
    ['█', UPPER_LEFT | UPPER_RIGHT | LOWER_LEFT | LOWER_RIGHT],
    ['▌', UPPER_LEFT | LOWER_LEFT],
    ['▐', UPPER_RIGHT | LOWER_RIGHT],
    ['▖', LOWER_LEFT],
    ['▗', LOWER_RIGHT],
    ['▘', UPPER_LEFT],
    ['▙', UPPER_LEFT | LOWER_LEFT | LOWER_RIGHT],
    ['▚', UPPER_LEFT | LOWER_RIGHT],
    ['▛', UPPER_LEFT | UPPER_RIGHT | LOWER_LEFT],
    ['▜', UPPER_LEFT | UPPER_RIGHT | LOWER_RIGHT],
    ['▝', UPPER_RIGHT],
    ['▞', UPPER_RIGHT | LOWER_LEFT],
    ['▟', UPPER_RIGHT | LOWER_LEFT | LOWER_RIGHT],
])

/**
 * Spans made only of blanks, `▀` and `█` already have their own treatment (`fullBlockCells` meters, the `▀` bar in `markBars`), so block
 * art must contain at least one other quarter glyph — the two passes never claim the same span.
 */
const BLOCK_ART_MARKER = /[▄▌▐▖-▟]/

/** Which rows of the cell a block-art rectangle covers: both halves, or only the top or bottom one. */
export type BlockArtPart = 'full' | 'top' | 'bottom'

/** One filled rectangle of block art, in half-cell columns: `x` from the span's left edge, `width` long. */
export interface BlockArtRect {
    x: number
    width: number
    part: BlockArtPart
}

/**
 * The filled rectangles of a span that is pure block art (Claude Code's `▐▛███▜▌` logo), else null. Adjacent half-columns with the same
 * fill merge into one rectangle, and a column filled top and bottom is one full-height rectangle, so the painted shape has no internal
 * edges — which is the point: drawn as glyphs, every cell boundary at a fractional cell width shows an antialiased seam, and two half-height
 * layers meeting at an odd row height leave one too. Every character is one cell (block elements are never wide).
 */
export function blockArtRects(text: string): BlockArtRect[] | null {
    if (!BLOCK_ART_MARKER.test(text)) return null
    const parts: (BlockArtPart | null)[] = []
    for (const char of text) {
        const bits = QUADRANT_BITS.get(char)
        if (bits === undefined) return null
        parts.push(columnPart(bits & UPPER_LEFT, bits & LOWER_LEFT), columnPart(bits & UPPER_RIGHT, bits & LOWER_RIGHT))
    }
    const rects: BlockArtRect[] = []
    let runStart = 0
    for (let column = 1; column <= parts.length; column++) {
        if (column < parts.length && parts[column] === parts[runStart]) continue
        const part = parts[runStart]
        if (part) rects.push({ x: runStart, width: column - runStart, part })
        runStart = column
    }
    return rects
}

function columnPart(top: number, bottom: number): BlockArtPart | null {
    if (top && bottom) return 'full'
    if (top) return 'top'
    if (bottom) return 'bottom'
    return null
}

/** Tile size and anchor of each part's layer inside the span box. */
const PART_LAYER: Record<BlockArtPart, { size: string; position: string }> = {
    full: { size: '100% 100%', position: '0 0' },
    top: { size: '100% 50%', position: '0 0' },
    bottom: { size: '100% 50%', position: '0 100%' },
}

/**
 * CSS background layers that paint `rects` in the span's own colour: one hard-stop gradient per part that has any fill, spanning the
 * whole span box, with stops in percent of its width. Percent of the span box — never `ch` sizes or one layer per rectangle — because
 * Chromium snaps each layer's tile to whole pixels and `1ch` is not exactly xterm's cell, which reopened a seam at every span boundary.
 * Hard stops are sampled per pixel, so two layers meeting at the same stop leave no gap.
 */
export function blockArtBackground(rects: BlockArtRect[], cells: number): { image: string; size: string; position: string } {
    const layers: { image: string; size: string; position: string }[] = []
    for (const part of ['full', 'top', 'bottom'] as const) {
        const stops = rects.filter(rect => rect.part === part).map(rect => fillStop(rect, cells))
        if (stops.length === 0) continue
        layers.push({ image: `linear-gradient(90deg, ${stops.join(', ')})`, ...PART_LAYER[part] })
    }
    return {
        image: layers.map(layer => layer.image).join(', '),
        size: layers.map(layer => layer.size).join(', '),
        position: layers.map(layer => layer.position).join(', '),
    }
}

/** Gradient stops for one rectangle: transparent up to its left edge, solid across it, transparent after (hard stops, no blend). */
function fillStop(rect: BlockArtRect, cells: number): string {
    const percent = (halfColumns: number) => `${Number(((halfColumns / (cells * 2)) * 100).toFixed(4))}%`
    const start = percent(rect.x)
    const end = percent(rect.x + rect.width)
    return `transparent ${start}, currentColor ${start} ${end}, transparent ${end}`
}
