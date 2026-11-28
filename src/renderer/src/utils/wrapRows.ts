/**
 * Visual row count of a diff line when DiffView wraps long lines. The wrap CSS (`white-space: break-spaces; line-break: anywhere`) breaks
 * between any two characters, so the greedy fill below matches what the browser lays out and the virtual scroller can place rows by
 * arithmetic instead of measuring the DOM. Printable ASCII is exact cell arithmetic on the monospace font; anything else (tabs, Thai,
 * CJK, emoji) walks grapheme clusters with measured widths.
 */

export interface WrapMetrics {
    /** Width of one monospace cell (px). */
    cell: number
    /** Width of the row's text column (px). */
    width: number
    /** CSS `tab-size`, in cells. */
    tabSize: number
    /** Measured width of one grapheme cluster (px) — cached by the caller. */
    measure: (cluster: string) => number
}

const PRINTABLE_ASCII = /^[\x20-\x7e]*$/
// Sub-pixel slack: layout and canvas round widths slightly differently.
const EPSILON = 0.01

let segmenter: Intl.Segmenter | null = null

export function wrappedRows(content: string, metrics: WrapMetrics): number {
    const { cell, width, tabSize, measure } = metrics
    if (!content || width <= 0 || cell <= 0) return 1
    if (PRINTABLE_ASCII.test(content)) {
        const perRow = Math.max(1, Math.floor((width + EPSILON) / cell))
        return Math.max(1, Math.ceil(content.length / perRow))
    }
    segmenter ??= new Intl.Segmenter(undefined, { granularity: 'grapheme' })
    const tabWidth = tabSize * cell
    let rows = 1
    let x = 0
    for (const { segment } of segmenter.segment(content)) {
        let advance = clusterWidth(segment, x, cell, tabWidth, measure)
        if (x > 0 && x + advance > width + EPSILON) {
            rows++
            x = 0
            advance = clusterWidth(segment, x, cell, tabWidth, measure)
        }
        x += advance
    }
    return rows
}

function clusterWidth(cluster: string, x: number, cell: number, tabWidth: number, measure: (cluster: string) => number): number {
    if (cluster === '\t') return tabWidth - (x % tabWidth)
    if (PRINTABLE_ASCII.test(cluster)) return cell * cluster.length
    return measure(cluster)
}
