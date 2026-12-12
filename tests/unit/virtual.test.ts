import { describe, expect, it } from 'vitest'

import { buildPrefix, indexAtOffset, uniformWindow, windowFor } from '../../src/renderer/src/utils/virtual'

describe('buildPrefix', () => {
    it('builds cumulative offsets with a trailing total', () => {
        expect([...buildPrefix([10, 20, 30])]).toEqual([0, 10, 30, 60])
    })
})

describe('indexAtOffset', () => {
    const prefix = buildPrefix([10, 20, 30])

    it('finds the row containing an offset', () => {
        expect(indexAtOffset(prefix, 0)).toBe(0)
        expect(indexAtOffset(prefix, 9)).toBe(0)
        expect(indexAtOffset(prefix, 10)).toBe(1)
        expect(indexAtOffset(prefix, 29)).toBe(1)
        expect(indexAtOffset(prefix, 30)).toBe(2)
        expect(indexAtOffset(prefix, 999)).toBe(3)
    })
})

describe('windowFor', () => {
    const prefix = buildPrefix([20, 20, 20])

    it('returns a zero window for empty prefixes', () => {
        expect(windowFor(buildPrefix([]), 0, 100, 0, 600)).toEqual({ start: 0, end: 0, padTop: 0, padBottom: 0 })
    })

    it('computes the visible range plus spacer heights', () => {
        const window = windowFor(prefix, 20, 20, 0, 600)
        expect(window.start).toBe(1)
        expect(window.end).toBe(3)
        expect(window.padTop).toBe(20)
        expect(window.padBottom).toBe(0)
    })

    it('falls back to the fallback viewport when the measured height is 0', () => {
        const window = windowFor(prefix, 0, 0, 0, 40)
        expect(window.end).toBe(3)
    })
})

describe('uniformWindow', () => {
    it('returns an empty window for an empty list', () => {
        expect(uniformWindow(0, 32, 0, 300, 8, 60)).toEqual({ start: 0, end: 0, padTop: 0, padBottom: 0 })
    })

    it('renders the fallback rows before the viewport is measured', () => {
        expect(uniformWindow(1000, 32, 0, 0, 8, 60)).toEqual({ start: 0, end: 68, padTop: 0, padBottom: 932 * 32 })
    })

    it('covers the viewport plus overscan on both sides', () => {
        // rows 50..59 are on screen (scrollTop 1600 / 32 = 50, 320px tall)
        expect(uniformWindow(1000, 32, 1600, 320, 8, 60)).toEqual({ start: 42, end: 68, padTop: 42 * 32, padBottom: 932 * 32 })
    })

    it('clamps at both ends of the list', () => {
        expect(uniformWindow(20, 32, -50, 320, 8, 60)).toEqual({ start: 0, end: 18, padTop: 0, padBottom: 2 * 32 })
        expect(uniformWindow(20, 32, 5000, 320, 8, 60)).toEqual({ start: 20, end: 20, padTop: 640, padBottom: 0 })
    })
})
