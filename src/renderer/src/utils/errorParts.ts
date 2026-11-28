/**
 * Splits an error message into the parts ErrorDialog lays out: a headline, the file list git prints as indented lines, and the
 * remaining prose as paragraphs. The dialog only ever receives one string (`notify(msg, 'error')`), so the structure is recovered from
 * the text itself; `raw` keeps the untouched message for Copy and the Raw output view.
 */

export interface ErrorParts {
    title: string
    files: string[]
    notes: string[]
    raw: string
}

const LEVEL_PREFIX = /^(?:error|fatal|hint|warning):\s*/i
// git's own failure lines; progress lines ("Pushing to origin") come first in stderr, so they must not win the title.
const FAILURE_LINE = /^(?:error|fatal):/i
// git lists paths indented by a tab (or spaces in some messages) under a "following files" line.
const INDENTED = /^(?:\t|\s{2,})\S/

function stripLevels(line: string): string {
    let text = line
    while (LEVEL_PREFIX.test(text)) text = text.replace(LEVEL_PREFIX, '')
    return text
}

export function parseErrorMessage(message: string): ErrorParts {
    const raw = message.trim()
    const lines = raw.split(/\r?\n/)
    const failureIndex = lines.findIndex(line => FAILURE_LINE.test(line.trim()))
    const titleIndex = failureIndex === -1 ? 0 : failureIndex
    const title = stripLevels(lines[titleIndex].trim()).replace(/:$/, '')

    const files: string[] = []
    const notes: string[] = []
    let paragraph: string[] = []
    const flush = () => {
        if (paragraph.length) notes.push(paragraph.join(' '))
        paragraph = []
    }

    lines.forEach((line, index) => {
        const text = line.trim()
        if (index === titleIndex || text === '') {
            flush()
            return
        }
        if (INDENTED.test(line)) {
            flush()
            files.push(text)
            return
        }
        // git's closing "Aborting" repeats what the dialog already says.
        if (/^Aborting\.?$/.test(text)) return
        // every prefixed line is its own statement; an unprefixed one continues a sentence git wrapped onto the next line
        if (LEVEL_PREFIX.test(text)) flush()
        paragraph.push(stripLevels(text))
    })
    flush()

    return { title: title || raw, files, notes, raw }
}
