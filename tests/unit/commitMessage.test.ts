import { describe, expect, it } from 'vitest'

import { splitCoAuthors } from '../../src/renderer/src/utils/commitMessage'

describe('splitCoAuthors', () => {
    it('moves co-author trailers out of the body', () => {
        const body = 'Explains the change.\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\n'
        expect(splitCoAuthors(body)).toEqual({
            text: 'Explains the change.',
            coAuthors: [{ name: 'Claude Opus 5.5', email: 'noreply@anthropic.com' }],
        })
    })

    it('keeps other trailers in the text', () => {
        const body = 'Text.\n\nSigned-off-by: A <a@x.io>\nCo-authored-by: B <b@x.io>'
        expect(splitCoAuthors(body)).toEqual({
            text: 'Text.\n\nSigned-off-by: A <a@x.io>',
            coAuthors: [{ name: 'B', email: 'b@x.io' }],
        })
    })

    it('handles a body that is only trailers and a missing email', () => {
        expect(splitCoAuthors('Co-authored-by: Someone')).toEqual({
            text: '',
            coAuthors: [{ name: 'Someone', email: '' }],
        })
    })

    it('leaves the body alone when the last paragraph is prose', () => {
        const body = 'Co-authored-by: in prose\nthis line is not a trailer'
        expect(splitCoAuthors(body)).toEqual({ text: body, coAuthors: [] })
    })

    it('handles CRLF bodies', () => {
        expect(splitCoAuthors('Line one\r\n\r\nCo-authored-by: B <b@x.io>\r\n')).toEqual({
            text: 'Line one',
            coAuthors: [{ name: 'B', email: 'b@x.io' }],
        })
    })
})
