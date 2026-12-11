import { describe, expect, it } from 'vitest'

import { compareVersions, releasesForApp } from '../../src/renderer/src/stores/updater'

const release = (tag: string, extra: { prerelease?: boolean; draft?: boolean } = {}) => ({ tag_name: tag, ...extra })

// GitHub lists the newest release first; both apps publish to the same repo.
const published = [
    release('v2.0.0-preview.2', { prerelease: true }),
    release('v1.9.17'),
    release('v2.0.0-preview.1', { prerelease: true }),
    release('v2.1.0', { draft: true }),
    release('v1.9.16'),
    release('v2.0.0'),
]
const tags = (list: { tag_name: string }[]) => list.map(r => r.tag_name)

describe('releasesForApp', () => {
    it('keeps the Electron app (1.x) on its own line', () => {
        expect(tags(releasesForApp(published, '1.9.15'))).toEqual(['v1.9.17', 'v1.9.16'])
    })

    it('keeps the Tauri app (2.x) on its own line, pre-releases only for a pre-release build', () => {
        expect(tags(releasesForApp(published, '2.0.0'))).toEqual(['v2.0.0'])
        expect(tags(releasesForApp(published, '2.0.0-preview.1'))).toEqual(['v2.0.0', 'v2.0.0-preview.2', 'v2.0.0-preview.1'])
    })

    it('finds nothing when the newest releases are all on the other line', () => {
        expect(releasesForApp([release('v2.0.0'), release('v2.0.1')], '1.9.15')).toEqual([])
    })
})

describe('compareVersions', () => {
    it('orders pre-releases of the same version', () => {
        expect(compareVersions('v2.0.0-preview.2', '2.0.0-preview.1')).toBe(1)
        expect(compareVersions('2.0.0-preview.10', '2.0.0-preview.9')).toBe(1)
        expect(compareVersions('2.0.0-preview.1', 'v2.0.0-preview.1')).toBe(0)
        expect(compareVersions('2.0.0', '2.0.0-preview.9')).toBe(1)
        expect(compareVersions('2.0.0-preview', '2.0.0-preview.1')).toBe(-1)
    })
})
