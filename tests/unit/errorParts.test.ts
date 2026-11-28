import { describe, expect, it } from 'vitest'

import { parseErrorMessage } from '../../src/renderer/src/utils/errorParts'

describe('parseErrorMessage', () => {
    it('splits a git checkout error into title, files and notes', () => {
        const message = [
            'error: Your local changes to the following files would be overwritten by checkout:',
            '\tsrc/main/git/changes.ts',
            '\tsrc/renderer/src/stores/ui.ts',
            'Please commit your changes or stash them before you switch branches.',
            'Aborting',
        ].join('\n')

        expect(parseErrorMessage(message)).toEqual({
            title: 'Your local changes to the following files would be overwritten by checkout',
            files: ['src/main/git/changes.ts', 'src/renderer/src/stores/ui.ts'],
            notes: ['Please commit your changes or stash them before you switch branches.'],
            raw: message,
        })
    })

    it('takes the first fatal line as the title over leading progress output and joins wrapped sentences', () => {
        const message = [
            'Pushing to origin',
            "fatal: 'origin' does not appear to be a git repository",
            'fatal: Could not read from remote repository.',
            '',
            'Please make sure you have the correct access rights',
            'and the repository exists.',
        ].join('\n')

        expect(parseErrorMessage(message)).toEqual({
            title: "'origin' does not appear to be a git repository",
            files: [],
            notes: [
                'Pushing to origin',
                'Could not read from remote repository.',
                'Please make sure you have the correct access rights and the repository exists.',
            ],
            raw: message,
        })
    })

    it('keeps a plain one-line message as the title only', () => {
        expect(parseErrorMessage('Copy failed')).toEqual({ title: 'Copy failed', files: [], notes: [], raw: 'Copy failed' })
    })

    it('strips level prefixes from notes', () => {
        const parts = parseErrorMessage("fatal: not a git repository\nhint: run 'git init' first")
        expect(parts.title).toBe('not a git repository')
        expect(parts.notes).toEqual(["run 'git init' first"])
    })

    it('handles CRLF output and space-indented paths', () => {
        const parts = parseErrorMessage('error: untracked files would be removed:\r\n    a.txt\r\n    b.txt')
        expect(parts.files).toEqual(['a.txt', 'b.txt'])
    })

    it('falls back to the whole message when stripping leaves nothing', () => {
        expect(parseErrorMessage('error:').title).toBe('error:')
    })
})
