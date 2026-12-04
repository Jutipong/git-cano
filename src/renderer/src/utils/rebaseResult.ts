import type { RebaseCommand } from '@shared/types'

export interface RebasePlanRow {
    command: RebaseCommand
    shortHash: string
    subject: string
    message: string
}

export interface RebaseResultCommit {
    /** Short hash of the commit that opens the group — stable key for the list. */
    key: string
    subject: string
    /** How many plan rows fold into this commit (1 = untouched by squash/fixup). */
    count: number
    reworded: boolean
    pauses: boolean
}

export interface RebaseResult {
    /** Newest first, like the graph. */
    commits: RebaseResultCommit[]
    /** A squash/fixup with no kept commit above it — git refuses such a todo. */
    orphanFold: boolean
}

/**
 * Previews the history an interactive-rebase plan produces. Rows come oldest first (the todo order): pick/reword/edit open a commit,
 * squash/fixup fold into the commit before them, drop disappears.
 */
export function previewRebase(rows: RebasePlanRow[]): RebaseResult {
    const commits: RebaseResultCommit[] = []
    let orphanFold = false
    for (const row of rows) {
        if (row.command === 'drop') continue
        const current = commits.at(-1)
        if (row.command === 'squash' || row.command === 'fixup') {
            if (!current) {
                orphanFold = true
                continue
            }
            current.count += 1
            // squash edits the combined message; fixup keeps the one above it.
            if (row.command === 'squash') current.reworded = true
            continue
        }
        const reworded = row.command === 'reword'
        commits.push({
            key: row.shortHash,
            subject: reworded ? row.message.trim() || row.subject : row.subject,
            count: 1,
            reworded,
            pauses: row.command === 'edit',
        })
    }
    return { commits: commits.reverse(), orphanFold }
}

/** One-line description under a result commit: "3 commits → 1 · new message", "a1b2c3d · unchanged". */
export function describeResultCommit(commit: RebaseResultCommit): string {
    const parts = [commit.count > 1 ? `${commit.count} commits → 1` : commit.key]
    if (commit.reworded) parts.push('new message')
    if (commit.pauses) parts.push('pauses to amend')
    if (parts.length === 1) parts.push('unchanged')
    return parts.join(' · ')
}
