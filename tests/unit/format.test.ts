import { describe, expect, it } from 'vitest'

import { formatAge, formatDatePattern, formatDateTime, formatShortDate, parseGitDate } from '../../src/renderer/src/utils/format'

describe('formatShortDate', () => {
    it('formats valid ISO dates as dd/mm/yyyy', () => {
        expect(formatShortDate('2026-01-15T12:30:00')).toBe('15/01/2026')
    })

    it('returns the raw value for invalid input', () => {
        expect(formatShortDate('not-a-date')).toBe('not-a-date')
    })
})

describe('formatDateTime', () => {
    it('formats date and time', () => {
        expect(formatDateTime('2026-01-15T09:05:00')).toBe('15/01/2026 09:05')
    })
})

describe('formatDatePattern', () => {
    it('replaces every supported token', () => {
        expect(formatDatePattern('2026-01-15T15:05:07', 'yyyy-MM-dd HH:mm:ss')).toBe('2026-01-15 15:05:07')
        expect(formatDatePattern('2026-01-15T15:05:07', 'yy/MM/dd hh:mm a')).toBe('26/01/15 03:05 PM')
        expect(formatDatePattern('2026-01-15T09:05:07', 'hh:mm a')).toBe('09:05 AM')
    })

    it('returns the raw value for invalid input', () => {
        expect(formatDatePattern('nope', 'yyyy')).toBe('nope')
    })
})

describe('formatAge', () => {
    const now = new Date('2026-12-04T12:00:00Z')

    it('steps from days to weeks, months and years', () => {
        expect(formatAge('2026-12-04T08:00:00Z', now)).toBe('today')
        expect(formatAge('2026-12-01T12:00:00Z', now)).toBe('3d')
        expect(formatAge('2026-11-06T12:00:00Z', now)).toBe('4w')
        expect(formatAge('2026-08-01T12:00:00Z', now)).toBe('4mo')
        expect(formatAge('2024-06-01T12:00:00Z', now)).toBe('2y')
    })

    it('returns empty text for an unreadable date', () => {
        expect(formatAge('nope', now)).toBe('')
    })
})

describe('parseGitDate', () => {
    it('reads git --date=iso output as strict ISO (WebKit rejects the raw form)', () => {
        expect(parseGitDate('2026-12-06 20:35:01 +0700').toISOString()).toBe('2026-12-06T13:35:01.000Z')
        expect(parseGitDate('2026-01-01 00:00:00 -0130').toISOString()).toBe('2026-01-01T01:30:00.000Z')
    })

    it('passes other formats through to Date', () => {
        expect(parseGitDate('2026-01-15T12:30:00Z').toISOString()).toBe('2026-01-15T12:30:00.000Z')
        expect(Number.isNaN(parseGitDate('not-a-date').getTime())).toBe(true)
    })
})
