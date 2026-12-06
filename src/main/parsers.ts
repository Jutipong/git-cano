import type {
    CommitDetails,
    CommitFile,
    CommitNode,
    DiffLine,
    DiffMeta,
    DiffStat,
    FileHistoryEntry,
    IgnoreSource,
    MergeCheck,
} from '@shared/types'

/**
 * Pure git-output parsers shared by the main process. Kept free of electron/simple-git imports so they can be unit-tested directly (see
 * tests/unit/parsers.test.ts).
 */

export function normalizeRef(raw: string): string | null {
    const s = raw.trim()
    if (!s) return null
    if (s.startsWith('HEAD -> ')) {
        const target = s.slice('HEAD -> '.length).trim()
        return `HEAD -> ${target.replace(/^refs\/heads\//, '')}`
    }
    if (s.startsWith('tag:')) {
        const name = s
            .slice(4)
            .trim()
            .replace(/\^\{\}$/, '')
            .replace(/^refs\/tags\//, '')
        return `tag: ${name}`
    }
    if (s.startsWith('refs/tags/')) return `tag: ${s.replace(/^refs\/tags\//, '').replace(/\^\{\}$/, '')}`
    if (s.startsWith('refs/remotes/')) {
        const short = s.replace(/^refs\/remotes\//, '')
        if (!short || short.endsWith('/HEAD')) return null
        return `remote:${short}`
    }
    if (s.startsWith('refs/heads/')) return s.replace(/^refs\/heads\//, '')
    if (s.endsWith('/HEAD')) return null
    return s
}

export function parseLog(text: string): CommitNode[] {
    const SEP = '\x1f'
    const REC = '\x1e'
    const commits: CommitNode[] = []
    for (const line of text.split(REC)) {
        const t = line.replace(/^\n/, '')
        if (!t.trim()) continue
        const [hash, parents, shortHash, author, authorEmail, date, refsRaw, subject, bodyMark] = t.split(SEP)
        const refs = refsRaw
            ? refsRaw
                  .trim()
                  .replace(/^\(/, '')
                  .replace(/\)$/, '')
                  .split(',')
                  .map(normalizeRef)
                  .filter((ref): ref is string => !!ref)
            : []
        commits.push({
            hash,
            shortHash,
            parents: parents ? parents.split(' ').filter(Boolean) : [],
            author,
            authorEmail: authorEmail || undefined,
            date,
            subject,
            // Only a presence marker travels with the log (`%<(1,trunc)%b`); the full body is lazy-loaded
            // through getCommitBody() when the message popover expands.
            hasBody: bodyMark?.trim() ? true : undefined,
            refs,
            lane: 0,
        })
    }
    return commits
}

/**
 * Moves every commit below all of its children, keeping git's order everywhere else. Plain `git log` sorts by commit date alone, so
 * commits that share a timestamp (scripted commits, a rebase, several cherry-picks) or carry a skewed clock can list a parent above
 * its child, and the graph then draws the lanes wrong. `--date-order` / `--topo-order` fix that inside git but walk the whole history
 * before printing the first commit (measured ~1s vs ~0.1s for 500 commits of a 200k-commit repo without a commit-graph file); this pass
 * only touches the loaded window. Only parents inside the window count, so the paging offsets (`--skip`) stay valid.
 */
export function orderParentsAfterChildren(commits: CommitNode[]): CommitNode[] {
    const indexByHash = new Map(commits.map((commit, index) => [commit.hash, index]))
    // How many children of each commit are still waiting to be placed.
    const pendingChildren = new Array<number>(commits.length).fill(0)
    let outOfOrder = false
    commits.forEach((commit, index) => {
        for (const parent of commit.parents) {
            const parentIndex = indexByHash.get(parent)
            if (parentIndex === undefined) continue
            pendingChildren[parentIndex]++
            if (parentIndex < index) outOfOrder = true
        }
    })
    if (!outOfOrder) return commits

    const ordered: CommitNode[] = []
    const placed = new Array<boolean>(commits.length).fill(false)
    // Commits the scan skipped (a child was still unplaced) whose children have all been placed since, ascending by git's order.
    const released: number[] = []
    let scan = 0
    while (ordered.length < commits.length) {
        let index: number
        if (released.length) {
            index = released.shift()!
        } else {
            while (placed[scan] || pendingChildren[scan] > 0) scan++
            index = scan
        }
        placed[index] = true
        ordered.push(commits[index])
        for (const parent of commits[index].parents) {
            const parentIndex = indexByHash.get(parent)
            if (parentIndex === undefined) continue
            pendingChildren[parentIndex]--
            // A parent the scan has not reached yet is picked up by the scan itself.
            if (pendingChildren[parentIndex] > 0 || parentIndex >= scan) continue
            const insertAt = released.findIndex(waiting => waiting > parentIndex)
            if (insertAt === -1) released.push(parentIndex)
            else released.splice(insertAt, 0, parentIndex)
        }
    }
    return ordered
}

/**
 * Hard cap on the diff payload sent to the renderer. Whole-file views ("show entire file", untracked files, unchanged-file snapshots)
 * otherwise turn a large file into one DiffLine object per line on both sides of the IPC; past the cap the list is cut with a visible
 * marker instead of driving the app into swap.
 */
export const MAX_DIFF_LINES = 20_000
function truncationMarker(hiddenLines: number): DiffLine {
    return { type: 'meta', oldNo: null, newNo: null, text: `… truncated — ${hiddenLines} more lines not shown (view too large)` }
}

export function capDiffLines(lines: DiffLine[]): DiffLine[] {
    if (lines.length <= MAX_DIFF_LINES) return lines
    return [...lines.slice(0, MAX_DIFF_LINES), truncationMarker(lines.length - MAX_DIFF_LINES)]
}

/**
 * Whole-file text → diff lines: `'ctx'` renders an unchanged-file snapshot, `'add'` an untracked/added file. Stops at MAX_DIFF_LINES while
 * building (same output as capDiffLines over the full list) — capping afterwards would first create one DiffLine per line of the file.
 */
export function textToDiffLines(file: string, content: string, kind: 'ctx' | 'add'): DiffLine[] {
    const texts = content.split('\n')
    if (texts[texts.length - 1] === '') texts.pop()
    const count = texts.length
    const lines: DiffLine[] =
        kind === 'ctx'
            ? [
                  { type: 'meta', oldNo: null, newNo: null, text: `snapshot ${file}` },
                  { type: 'hunk', oldNo: null, newNo: null, text: `@@ -1,${count} +1,${count} @@` },
              ]
            : [
                  { type: 'meta', oldNo: null, newNo: null, text: `diff --git a/${file} b/${file}` },
                  { type: 'hunk', oldNo: null, newNo: null, text: `@@ -0,0 +1,${count} @@` },
              ]
    const shown = Math.min(count, MAX_DIFF_LINES - lines.length)
    for (let i = 0; i < shown; i++) {
        const lineNo = i + 1
        if (kind === 'ctx') lines.push({ type: 'ctx', oldNo: lineNo, newNo: lineNo, text: ` ${texts[i]}` })
        else lines.push({ type: 'add', oldNo: null, newNo: lineNo, text: `+${texts[i]}` })
    }
    if (shown < count) lines.push(truncationMarker(count - shown))
    return lines
}

export function parseDiff(text: string, file?: string): DiffLine[] {
    const lines: DiffLine[] = file ? [{ type: 'meta', oldNo: null, newNo: null, text: `diff --git a/${file} b/${file}` }] : []
    let oldNo = 0
    let newNo = 0

    for (const line of text.split('\n')) {
        if (
            line.startsWith('diff ') ||
            line.startsWith('index ') ||
            line.startsWith('--- ') ||
            line.startsWith('+++ ') ||
            line.startsWith('similarity ') ||
            line.startsWith('rename ')
        ) {
            continue
        }
        if (line.startsWith('@@')) {
            const m = /@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(line)
            oldNo = m ? parseInt(m[1], 10) : 0
            newNo = m ? parseInt(m[2], 10) : 0
            lines.push({ type: 'hunk', oldNo: null, newNo: null, text: line })
        } else if (line.startsWith('+')) {
            lines.push({ type: 'add', oldNo: null, newNo: newNo++, text: line })
        } else if (line.startsWith('-')) {
            lines.push({ type: 'del', oldNo: oldNo++, newNo: null, text: line })
        } else if (line.startsWith(' ')) {
            lines.push({ type: 'ctx', oldNo: oldNo++, newNo: newNo++, text: line })
        } else if (line.startsWith('\\')) {
            lines.push({ type: 'meta', oldNo: null, newNo: null, text: line })
        }
    }
    return lines
}

/**
 * Escapes the gitignore glob metacharacters (`\ * ? [ ]`) so a path can be written as a literal rule. Windows allows `[`/`]` in file and
 * folder names, and an unescaped `[1]` is read as a character class — the rule then never matches the intended file (and may match an
 * unrelated one like `1`).
 */
export function escapeGitignorePath(relativePath: string): string {
    return relativePath.replace(/[\\*?[\]]/g, '\\$&')
}

/** Parses one `git check-ignore -v` line (`<source>:<line>:<pattern>\t<path>`); null when git printed no match. */
export function parseCheckIgnore(text: string): IgnoreSource | null {
    // The source is matched lazily so a Windows drive colon (`C:/…`) stays part of it.
    const match = /^(.+?):(\d+):(.*)\t/.exec(text)
    if (!match) return null
    return { source: match[1], line: Number(match[2]), pattern: match[3] }
}

/**
 * Per-section cap for AI prompt context. The final prompt is truncated to 16k chars in opencode.ts anyway, so a multi-megabyte diff is cut
 * here before extra full-size string copies pile up in `parts`.
 */
export const AI_CONTEXT_SECTION_MAX = 20_000
export function capContextSection(text: string): string {
    if (text.length <= AI_CONTEXT_SECTION_MAX) return text
    const cut = text.lastIndexOf('\n', AI_CONTEXT_SECTION_MAX)
    return `${text.slice(0, cut > 0 ? cut : AI_CONTEXT_SECTION_MAX)}\n… (truncated)`
}

/** Parses `git diff --numstat` output into a path → additions/deletions map. */
export function parseNumstatMap(text: string): Map<string, { additions: number; deletions: number }> {
    const map = new Map<string, { additions: number; deletions: number }>()
    for (const line of text.split('\n')) {
        if (!line.trim()) continue
        const [add, del, ...pathParts] = line.split('\t')
        map.set(pathParts.join('\t'), {
            additions: add === '-' ? 0 : Number.parseInt(add, 10) || 0,
            deletions: del === '-' ? 0 : Number.parseInt(del, 10) || 0,
        })
    }
    return map
}

/** Parses `git diff --name-status` output, joining in the matching numstat entries. */
export function parseNameStatus(text: string, stats: Map<string, { additions: number; deletions: number }>): CommitFile[] {
    return text
        .trim()
        .split('\n')
        .filter(Boolean)
        .map(line => {
            const [status, ...pathParts] = line.split('\t')
            const path = pathParts.join('\t')
            return { path, status, ...(stats.get(path) ?? { additions: 0, deletions: 0 }) }
        })
}

/**
 * Parses the single `git show -m --first-parent --no-renames --raw --numstat --format=%H%x1f%an%x1f%ae%x1f%aI%x1f%P%x1f%B%x1e`
 * that `getCommitDetails()` runs: the header up to `\x1e`, then raw lines (`:100644 100644 <sha> <sha> M\tpath`) and numstat lines.
 */
export function parseCommitShow(output: string): CommitDetails {
    const headerEnd = output.indexOf('\u001e')
    const [hash = '', author = '', email = '', date = '', parents = '', message = ''] = output.slice(0, headerEnd).split('\u001f')
    const nameStatusLines: string[] = []
    const numstatLines: string[] = []
    for (const line of output.slice(headerEnd + 1).split('\n')) {
        // Keep `M\tpath` from a raw line — the name-status shape `parseNameStatus` reads.
        if (line.startsWith(':')) nameStatusLines.push(line.slice(line.lastIndexOf(' ', line.indexOf('\t')) + 1))
        else if (line.trim()) numstatLines.push(line)
    }
    return {
        hash,
        message: message.trim(),
        author,
        email,
        date,
        parents: parents.split(' ').filter(Boolean),
        files: parseNameStatus(nameStatusLines.join('\n'), parseNumstatMap(numstatLines.join('\n'))),
    }
}

/**
 * Binary/image meta of one commit file, read off its non-empty `git show` diff: a file the commit deletes has no blob at the
 * commit (no image, not binary), and git's own `Binary files … differ` line marks a binary change.
 */
export function commitDiffMeta(diffText: string, image: boolean): DiffMeta {
    if (/^deleted file mode /m.test(diffText)) return { binary: false, image: false }
    return { binary: /^Binary files /m.test(diffText), image }
}

/** Parses `git merge-tree --write-tree --name-only` output into the dry-run conflict check result. */
export function parseMergeTreeOutput(stdout: string): MergeCheck {
    // Success: a single tree OID line. Conflict (exit 1): tree OID, then with
    // --name-only one conflicted file per line until a blank line, then
    // informational messages ("CONFLICT (content): Merge conflict in …").
    const lines = stdout.split('\n').map(line => line.trim())
    const conflicts: string[] = []
    for (const line of lines.slice(1)) {
        if (!line) break
        conflicts.push(line)
    }
    if (!conflicts.length && lines.some(line => /^CONFLICT\b/.test(line))) {
        // No --name-only names parsed — fall back to the message lines.
        for (const line of lines) {
            const match = line.match(/^CONFLICT.*Merge conflict in (.+)$/)
            if (match) conflicts.push(match[1].trim())
        }
    }
    return { supported: true, fastForward: false, conflicts }
}

/**
 * Parses `git log --follow --numstat --pretty=format:<RS>%H<US>%h<US>%an<US>%aI<US>%s` for one file. The record separator leads each
 * record because numstat lines follow the header, so they belong to the record they trail. A binary change (`-\t-`) has no counts.
 */
export function parseFileHistory(text: string): FileHistoryEntry[] {
    return text
        .split('\x1e')
        .filter(record => record.trim())
        .map(record => {
            const [header, ...statLines] = record.replace(/^\n/, '').split('\n')
            const [hash, shortHash, author, date, subject] = header.split('\x1f')
            let additions: number | null = null
            let deletions: number | null = null
            for (const line of statLines) {
                const [add, del] = line.split('\t')
                if (add === undefined || del === undefined || add === '-' || del === '-') continue
                additions = (additions ?? 0) + (Number.parseInt(add, 10) || 0)
                deletions = (deletions ?? 0) + (Number.parseInt(del, 10) || 0)
            }
            return { hash, shortHash, parents: [], author, date, subject, refs: [], lane: 0, additions, deletions }
        })
}

/** Parses `git diff --shortstat` ("3 files changed, 12 insertions(+), 4 deletions(-)"); empty output is no change. */
export function parseShortStat(text: string): DiffStat {
    const count = (pattern: RegExp) => Number.parseInt(text.match(pattern)?.[1] ?? '0', 10)
    return {
        files: count(/(\d+) files? changed/),
        additions: count(/(\d+) insertions?\(\+\)/),
        deletions: count(/(\d+) deletions?\(-\)/),
    }
}
