import { describe, expect, it } from 'vitest'

import { parseReleaseNotes, stripMarkdown } from '../../src/renderer/src/utils/changelog'
import { editorTargetOptions } from '../../src/renderer/src/utils/openIn'
import { isBrowserPreviewPath, isPreviewablePath } from '../../src/renderer/src/utils/preview'
import { isFreeZenId, toGoModel } from '../../src/shared/models'

describe('isPreviewablePath', () => {
    it('accepts markdown and json variants', () => {
        expect(isPreviewablePath('README.md')).toBe(true)
        expect(isPreviewablePath('docs/guide.MARKDOWN')).toBe(true)
        expect(isPreviewablePath('a.mdown')).toBe(true)
        expect(isPreviewablePath('data.json')).toBe(true)
    })

    it('rejects other files', () => {
        expect(isPreviewablePath('app.ts')).toBe(false)
        expect(isPreviewablePath('notes.txt')).toBe(false)
    })
})

describe('isBrowserPreviewPath', () => {
    it('accepts html, htm and pdf variants', () => {
        expect(isBrowserPreviewPath('index.html')).toBe(true)
        expect(isBrowserPreviewPath('docs/page.HTM')).toBe(true)
        expect(isBrowserPreviewPath('docs/report.PDF')).toBe(true)
    })

    it('rejects the in-app preview formats and other files', () => {
        expect(isBrowserPreviewPath('README.md')).toBe(false)
        expect(isBrowserPreviewPath('data.json')).toBe(false)
        expect(isBrowserPreviewPath('page.xhtml')).toBe(false)
    })
})

describe('editorTargetOptions', () => {
    it('always offers the OS default and VS Code, then detected editors', () => {
        expect(editorTargetOptions(null).map(option => option.target)).toEqual(['default', 'vscode'])
        expect(
            editorTargetOptions({
                csharp: true,
                kiro: 'kiro',
                notepadpp: 'notepad++.exe',
                rider: 'rider',
                visualStudio: 'devenv',
            }).map(option => option.target)
        ).toEqual(['default', 'vscode', 'rider', 'kiro', 'notepadpp'])
    })
})

describe('stripMarkdown', () => {
    it('strips headings, marks, links, code fences and bullets', () => {
        const body = ['## Fixes', '', '- **bold** item', '- [link](https://example.com)', '', '```js', 'const x = 1', '```'].join('\n')
        const text = stripMarkdown(body)
        expect(text).not.toContain('#')
        expect(text).not.toContain('**')
        expect(text).not.toContain('https://example.com')
        expect(text).not.toContain('const x = 1')
        expect(text).toContain('Fixes')
        expect(text).toContain('• bold item')
        expect(text).toContain('• link')
    })
})

describe('models', () => {
    it('detects free Zen ids', () => {
        expect(isFreeZenId('grok-code-fast-free')).toBe(true)
        expect(isFreeZenId('big-pickle')).toBe(true)
        expect(isFreeZenId('claude-sonnet-4')).toBe(false)
    })

    it('marks free models in the GoModel wrapper', () => {
        expect(toGoModel('x-free')).toEqual({ id: 'x-free', name: 'x-free', free: true })
        expect(toGoModel('x')).toEqual({ id: 'x', name: 'x' })
    })
})

describe('parseReleaseNotes', () => {
    it('splits area and kind headings into plain-text groups', () => {
        const body = [
            '## Core',
            '### Improvements',
            '- Watch the **working tree** for changes',
            '- See [stash](https://x) conflicts',
            '### Bugfixes',
            '* Discard in one batch',
            '',
            '## UI',
            '### Improvements',
            '- Pick the `interface` font',
        ].join('\n')
        expect(parseReleaseNotes(body)).toEqual([
            {
                area: 'Core',
                groups: [
                    { kind: 'Improvements', items: ['Watch the working tree for changes', 'See stash conflicts'] },
                    { kind: 'Bugfixes', items: ['Discard in one batch'] },
                ],
            },
            { area: 'UI', groups: [{ kind: 'Improvements', items: ['Pick the interface font'] }] },
        ])
    })

    it('keeps notes that have no headings and drops empty sections', () => {
        expect(parseReleaseNotes('Just a fix.\n\n## Empty\n')).toEqual([{ area: '', groups: [{ kind: '', items: ['Just a fix.'] }] }])
        expect(parseReleaseNotes('')).toEqual([])
    })
})
