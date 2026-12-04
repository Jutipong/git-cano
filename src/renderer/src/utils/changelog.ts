/**
 * Renders a GitHub release body as plain text. The changelog modal shows the result inside a `pre-wrap` block and never uses v-html, so no
 * markdown library and no HTML sanitizing is needed.
 */
export function stripMarkdown(body: string): string {
    const lines = body
        .replace(/```[\s\S]*?```/g, '')
        .replace(/~~~[\s\S]*?~~~/g, '')
        .split('\n')
        .map(line => {
            // images (incl. badges) carry no text
            let text = line.replace(/!\[[^\]]*\]\([^)]*\)/g, '')
            // links -> label
            text = text.replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
            // bare autolinks
            text = text.replace(/<(https?:\/\/[^>\s]+)>/g, '$1')
            // headings -> plain text, keeping the indent as a section gap
            text = text.replace(/^\s{0,3}#{1,6}\s*/, '')
            // blockquote
            text = text.replace(/^\s{0,3}>\s?/, '')
            // inline marks
            text = text.replace(/`([^`]*)`/g, '$1')
            text = text.replace(/\*\*\*([^*]+)\*\*\*/g, '$1')
            text = text.replace(/\*\*([^*]+)\*\*/g, '$1')
            text = text.replace(/(^|[^*])\*([^*\n]+)\*/g, '$1$2')
            text = text.replace(/__([^_]+)__/g, '$1')
            text = text.replace(/(^|[^_\w])_([^_\n]+)_/g, '$1$2')
            text = text.replace(/~~([^~]+)~~/g, '$1')
            // bullet / checkbox lists
            const bullet = text.match(/^(\s*)([-*+]|\d+[.)])\s+(.*)$/)
            if (bullet) {
                const marker = /^\d+[.)]$/.test(bullet[2]!) ? `${bullet[2]} ` : '• '
                text = `${bullet[1]}${marker}${bullet[3]}`
            }
            return text.replace(/\s+$/, '')
        })

    // collapse runs of blank lines into a single gap
    return lines
        .join('\n')
        .replace(/\n{3,}/g, '\n\n')
        .trim()
}

export interface ReleaseNoteGroup {
    /** The `###` heading (Improvements / Bugfixes …), empty when the notes have none. */
    kind: string
    items: string[]
}

export interface ReleaseNoteSection {
    /** The `##` heading (Core / UI …), empty when the notes have none. */
    area: string
    groups: ReleaseNoteGroup[]
}

/**
 * Splits a release body written in the release-note style (`## Area` → `### Improvements` / `### Bugfixes` → bullets) into
 * plain-text sections for the What's new modal. Lines outside that shape still land in a section, so no note is dropped.
 */
export function parseReleaseNotes(body: string): ReleaseNoteSection[] {
    const sections: ReleaseNoteSection[] = []
    const currentGroup = (): ReleaseNoteGroup => {
        if (!sections.length) sections.push({ area: '', groups: [] })
        const section = sections[sections.length - 1]!
        if (!section.groups.length) section.groups.push({ kind: '', items: [] })
        return section.groups[section.groups.length - 1]!
    }
    const withoutCode = body.replace(/```[\s\S]*?```/g, '').replace(/~~~[\s\S]*?~~~/g, '')
    for (const raw of withoutCode.split('\n')) {
        const heading = raw.match(/^\s{0,3}(#{1,6})\s+(.*)$/)
        if (heading) {
            const title = stripMarkdown(heading[2]!)
            if (heading[1]!.length <= 2) sections.push({ area: title, groups: [] })
            else {
                if (!sections.length) sections.push({ area: '', groups: [] })
                sections[sections.length - 1]!.groups.push({ kind: title, items: [] })
            }
            continue
        }
        const text = stripMarkdown(raw.replace(/^\s*([-*+]|\d+[.)])\s+(\[[ xX]\]\s+)?/, ''))
        if (text) currentGroup().items.push(text)
    }
    return sections
        .map(section => ({ ...section, groups: section.groups.filter(group => group.items.length) }))
        .filter(section => section.groups.length)
}
