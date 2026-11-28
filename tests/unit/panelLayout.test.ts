import { describe, expect, it } from 'vitest'

import {
    CENTER_MIN_WIDTH,
    PANEL_CHROME_WIDTH,
    RIGHT_PANEL_MAX_WIDTH,
    RIGHT_PANEL_MIN_WIDTH,
    SIDEBAR_MAX_WIDTH,
    SIDEBAR_MIN_WIDTH,
    computePanelWidths,
} from '../../src/renderer/src/utils/panelLayout'

/** A window just wide enough for both floors plus the center's floor, with a little slack to share out. */
const NARROW_WINDOW = SIDEBAR_MIN_WIDTH + RIGHT_PANEL_MIN_WIDTH + CENTER_MIN_WIDTH + PANEL_CHROME_WIDTH + 30

describe('computePanelWidths', () => {
    it('keeps the preferred widths when all three columns fit', () => {
        expect(computePanelWidths(1400, 360, 400)).toEqual({ sidebar: 360, right: 400 })
    })

    it('shrinks both panels proportionally when the window narrows', () => {
        const { sidebar, right } = computePanelWidths(NARROW_WINDOW, 380, 440)
        expect(sidebar).toBeLessThan(380)
        expect(right).toBeLessThan(440)
        expect(sidebar).toBeGreaterThanOrEqual(SIDEBAR_MIN_WIDTH)
        expect(right).toBeGreaterThanOrEqual(RIGHT_PANEL_MIN_WIDTH)
        expect(sidebar + right + CENTER_MIN_WIDTH).toBeLessThanOrEqual(NARROW_WINDOW - PANEL_CHROME_WIDTH)
    })

    it('gives the panels their maximum slack before the center reaches its floor', () => {
        const { sidebar, right } = computePanelWidths(NARROW_WINDOW, SIDEBAR_MAX_WIDTH, RIGHT_PANEL_MAX_WIDTH)
        expect(sidebar + right + CENTER_MIN_WIDTH).toBeLessThanOrEqual(NARROW_WINDOW - PANEL_CHROME_WIDTH)
        expect(sidebar).toBeGreaterThanOrEqual(SIDEBAR_MIN_WIDTH)
        expect(right).toBeGreaterThanOrEqual(RIGHT_PANEL_MIN_WIDTH)
    })

    it('clamps preferred widths to the drag bounds', () => {
        expect(computePanelWidths(1400, 100, 900)).toEqual({ sidebar: SIDEBAR_MIN_WIDTH, right: RIGHT_PANEL_MAX_WIDTH })
    })

    it('falls back to the floors when even the floors do not fit', () => {
        expect(computePanelWidths(800, 280, 360)).toEqual({ sidebar: SIDEBAR_MIN_WIDTH, right: RIGHT_PANEL_MIN_WIDTH })
    })
})
