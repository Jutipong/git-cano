export interface CoAuthor {
    name: string
    email: string
}

export interface CommitBodyParts {
    /** The body without the `Co-authored-by` trailers (other trailers stay). */
    text: string
    coAuthors: CoAuthor[]
}

const TRAILER = /^[A-Za-z][\w-]*:\s+\S/
const CO_AUTHOR = /^co-authored-by:\s*(.+?)\s*(?:<([^>]*)>)?\s*$/i

/**
 * Pulls `Co-authored-by` lines out of the body's trailer block so the popover can show them as people.
 * Git only treats the last paragraph as trailers when every line in it is `Key: value`, so a mention in
 * the prose stays in the text.
 */
export function splitCoAuthors(body: string): CommitBodyParts {
    const lines = body.replace(/\s+$/, '').split(/\r?\n/)
    let start = lines.length
    while (start > 0 && lines[start - 1].trim() !== '') start--
    const block = lines.slice(start)
    if (block.length === 0 || !block.every(line => TRAILER.test(line))) return { text: body.trim(), coAuthors: [] }

    const coAuthors: CoAuthor[] = []
    const kept: string[] = []
    for (const line of block) {
        const match = CO_AUTHOR.exec(line)
        if (match) coAuthors.push({ name: match[1], email: match[2] ?? '' })
        else kept.push(line)
    }
    const text = [...lines.slice(0, start), ...kept].join('\n').trim()
    return { text, coAuthors }
}
