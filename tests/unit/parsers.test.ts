import { describe, expect, it } from 'vitest'

import {
    AI_CONTEXT_SECTION_MAX,
    MAX_DIFF_LINES,
    capContextSection,
    capDiffLines,
    commitDiffMeta,
    escapeGitignorePath,
    parseCheckIgnore,
    normalizeRef,
    parseCommitShow,
    parseDiff,
    orderParentsAfterChildren,
    parseLog,
    parseMergeTreeOutput,
    parseNameStatus,
    parseNumstatMap,
    parseFileHistory,
    parseShortStat,
    textToDiffLines,
} from '../../src/main/parsers'

import type { CommitNode, DiffLine } from '../../src/shared/types'

const SEP = '\x1f'
const REC = '\x1e'

function logRecord(fields: {
    hash: string
    parents: string
    shortHash: string
    author: string
    email: string
    date: string
    refs: string
    subject: string
    bodyMark: string
}): string {
    return [
        fields.hash,
        fields.parents,
        fields.shortHash,
        fields.author,
        fields.email,
        fields.date,
        fields.refs,
        fields.subject,
        fields.bodyMark,
    ].join(SEP)
}

function ctx(text: string): DiffLine {
    return { type: 'ctx', oldNo: 1, newNo: 1, text: ` ${text}` }
}

describe('normalizeRef', () => {
    it('normalizes heads, HEAD, tags and remotes', () => {
        expect(normalizeRef('HEAD -> refs/heads/main')).toBe('HEAD -> main')
        expect(normalizeRef('refs/heads/feature')).toBe('feature')
        expect(normalizeRef('tag: refs/tags/v1.0^{}')).toBe('tag: v1.0')
        expect(normalizeRef('refs/tags/v2')).toBe('tag: v2')
        expect(normalizeRef('refs/remotes/origin/main')).toBe('remote:origin/main')
    })

    it('drops remote HEAD symrefs and blanks', () => {
        expect(normalizeRef('refs/remotes/origin/HEAD')).toBeNull()
        expect(normalizeRef('  ')).toBeNull()
    })
})

describe('parseLog', () => {
    it('parses fields, parents, refs and the hasBody marker', () => {
        const first = logRecord({
            hash: 'a'.repeat(40),
            parents: 'b'.repeat(40),
            shortHash: 'aaaaaaa',
            author: 'Alice',
            email: 'alice@example.com',
            date: '2026-01-01T00:00:00+00:00',
            refs: ' (HEAD -> main, tag: v1, refs/remotes/origin/main)',
            subject: 'feat: add notes',
            bodyMark: 'B',
        })
        const second = logRecord({
            hash: 'c'.repeat(40),
            parents: '',
            shortHash: 'ccccccc',
            author: 'Bob',
            email: '',
            date: '2026-01-02T00:00:00+00:00',
            refs: '',
            subject: 'chore: root',
            bodyMark: ' ',
        })
        const text = `${first}${REC}\n${second}${REC}`

        const commits = parseLog(text)
        expect(commits).toHaveLength(2)
        expect(commits[0]).toMatchObject({
            hash: 'a'.repeat(40),
            shortHash: 'aaaaaaa',
            author: 'Alice',
            authorEmail: 'alice@example.com',
            subject: 'feat: add notes',
            parents: ['b'.repeat(40)],
            refs: ['HEAD -> main', 'tag: v1', 'remote:origin/main'],
            hasBody: true,
            lane: 0,
        })
        // The truncation marker pads empty bodies with a space — that must NOT count as a body.
        expect(commits[1]!.hasBody).toBeUndefined()
        expect(commits[1]!.authorEmail).toBeUndefined()
        expect(commits[1]!.parents).toEqual([])
        expect(commits[1]!.refs).toEqual([])
    })
})

describe('orderParentsAfterChildren', () => {
    /** Minimal commits from `hash:parent1,parent2` specs, in the order given. */
    function commitsOf(...specs: string[]): CommitNode[] {
        return specs.map(spec => {
            const [hash, parents = ''] = spec.split(':')
            return { hash, shortHash: hash, parents: parents.split(',').filter(Boolean), author: '', date: '', subject: hash, refs: [], lane: 0 }
        })
    }

    function hashes(commits: CommitNode[]): string[] {
        return commits.map(commit => commit.hash)
    }

    it('returns the same array when every parent already sits below its children', () => {
        const commits = commitsOf('d:c', 'c:a,b', 'b:root', 'a:root', 'root')
        expect(orderParentsAfterChildren(commits)).toBe(commits)
    })

    it('fixes the same-second order of a merge (git lists the root above its children)', () => {
        // What plain `git log` printed for the e2e commit-view fixture, where all five commits share one timestamp.
        const commits = commitsOf('delete:merge', 'side:root', 'merge:main,side', 'root', 'main:root')
        expect(hashes(orderParentsAfterChildren(commits))).toEqual(['delete', 'merge', 'side', 'main', 'root'])
    })

    it('fixes a skewed clock on a linear history', () => {
        // The child carries an older date than its parent, so git lists the parent first.
        expect(hashes(orderParentsAfterChildren(commitsOf('b', 'a:b')))).toEqual(['a', 'b'])
        expect(hashes(orderParentsAfterChildren(commitsOf('a:b', 'c:a', 'b')))).toEqual(['c', 'a', 'b'])
    })

    it('keeps unrelated commits in git order and ignores parents outside the window', () => {
        const commits = commitsOf('x:outside', 'p', 'y:outside', 'q:p', 'z:outside')
        expect(hashes(orderParentsAfterChildren(commits))).toEqual(['x', 'y', 'q', 'p', 'z'])
    })
})

describe('parseDiff', () => {
    it('parses hunk headers and line numbers', () => {
        const text = [
            'diff --git a/f.txt b/f.txt',
            'index 1111111..2222222 100644',
            '--- a/f.txt',
            '+++ b/f.txt',
            '@@ -1,3 +1,3 @@',
            ' ctx one',
            '-old line',
            '+new line',
            ' ctx two',
            '\\ No newline at end of file',
        ].join('\n')

        const lines = parseDiff(text, 'f.txt')
        expect(lines[0]).toMatchObject({ type: 'meta', text: 'diff --git a/f.txt b/f.txt' })
        expect(lines[1]).toMatchObject({ type: 'hunk', text: '@@ -1,3 +1,3 @@' })
        expect(lines[2]).toMatchObject({ type: 'ctx', oldNo: 1, newNo: 1 })
        expect(lines[3]).toMatchObject({ type: 'del', oldNo: 2, newNo: null })
        expect(lines[4]).toMatchObject({ type: 'add', oldNo: null, newNo: 2 })
        expect(lines[5]).toMatchObject({ type: 'ctx', oldNo: 3, newNo: 3 })
        expect(lines[6]).toMatchObject({ type: 'meta', text: '\\ No newline at end of file' })
    })
})

describe('capDiffLines', () => {
    it('returns the same array when under the cap', () => {
        const lines = [ctx('a'), ctx('b')]
        expect(capDiffLines(lines)).toBe(lines)
    })

    it('truncates at the cap and appends a marker', () => {
        const lines = Array.from({ length: MAX_DIFF_LINES + 5 }, (_, i) => ctx(`line ${i}`))
        const capped = capDiffLines(lines)
        expect(capped).toHaveLength(MAX_DIFF_LINES + 1)
        expect(capped[MAX_DIFF_LINES]).toMatchObject({ type: 'meta' })
        expect(capped[MAX_DIFF_LINES]!.text).toContain('truncated')
        expect(capped[MAX_DIFF_LINES]!.text).toContain('5 more lines')
    })
})

describe('textToDiffLines', () => {
    it('renders a snapshot as numbered context lines and drops the trailing newline', () => {
        expect(textToDiffLines('a.txt', 'one\ntwo\n', 'ctx')).toEqual([
            { type: 'meta', oldNo: null, newNo: null, text: 'snapshot a.txt' },
            { type: 'hunk', oldNo: null, newNo: null, text: '@@ -1,2 +1,2 @@' },
            { type: 'ctx', oldNo: 1, newNo: 1, text: ' one' },
            { type: 'ctx', oldNo: 2, newNo: 2, text: ' two' },
        ])
    })

    it('renders an added file as + lines', () => {
        expect(textToDiffLines('b.txt', 'x', 'add')).toEqual([
            { type: 'meta', oldNo: null, newNo: null, text: 'diff --git a/b.txt b/b.txt' },
            { type: 'hunk', oldNo: null, newNo: null, text: '@@ -0,0 +1,1 @@' },
            { type: 'add', oldNo: null, newNo: 1, text: '+x' },
        ])
    })

    it('stops at the cap with the same output capDiffLines gives over the full list', () => {
        const content = Array.from({ length: MAX_DIFF_LINES + 10 }, (_, i) => `line ${i}`).join('\n')
        const capped = textToDiffLines('big.txt', content, 'add')
        expect(capped).toHaveLength(MAX_DIFF_LINES + 1)
        expect(capped[MAX_DIFF_LINES - 1]).toMatchObject({ type: 'add', newNo: MAX_DIFF_LINES - 2 })
        // 2 header lines + (MAX + 10) content lines, MAX shown → 12 hidden — what capDiffLines reports for the uncapped list.
        expect(capped[MAX_DIFF_LINES]!.text).toContain('12 more lines')
    })
})

describe('parseCheckIgnore', () => {
    it('reads the rule file, line and pattern', () => {
        expect(parseCheckIgnore('.gitignore:2:*.log\tsrc/debug.log\n')).toEqual({ source: '.gitignore', line: 2, pattern: '*.log' })
    })

    it('keeps the drive colon of an absolute global excludes file', () => {
        expect(parseCheckIgnore('C:/Users/me/.gitignore_global:7:*.tmp\ta.tmp\n')).toEqual({
            source: 'C:/Users/me/.gitignore_global',
            line: 7,
            pattern: '*.tmp',
        })
    })

    it('returns null when nothing matched', () => {
        expect(parseCheckIgnore('')).toBeNull()
    })
})

describe('escapeGitignorePath', () => {
    it('leaves ordinary paths untouched', () => {
        expect(escapeGitignorePath('src/main/git.ts')).toBe('src/main/git.ts')
        expect(escapeGitignorePath('a b/c-d_e.txt')).toBe('a b/c-d_e.txt')
    })

    it('escapes gitignore glob metacharacters', () => {
        expect(escapeGitignorePath('build[1]/out.txt')).toBe('build\\[1\\]/out.txt')
        expect(escapeGitignorePath('test[1].txt')).toBe('test\\[1\\].txt')
        expect(escapeGitignorePath('a*b?c')).toBe('a\\*b\\?c')
        expect(escapeGitignorePath('back\\slash')).toBe('back\\\\slash')
    })
})

describe('capContextSection', () => {
    it('leaves short text untouched', () => {
        const text = 'small diff'
        expect(capContextSection(text)).toBe(text)
    })

    it('cuts on a line boundary and marks the truncation', () => {
        const line = 'x'.repeat(99)
        const text = Array.from({ length: 400 }, () => line).join('\n')
        const capped = capContextSection(text)
        expect(capped.length).toBeLessThanOrEqual(AI_CONTEXT_SECTION_MAX + 20)
        expect(capped.endsWith('… (truncated)')).toBe(true)
        expect(capped).not.toContain('xx…')
    })
})

describe('parseNumstatMap', () => {
    it('maps paths to additions/deletions and treats binary entries as zero', () => {
        const map = parseNumstatMap('12\t3\tsrc/a.ts\n-\t-\timg.png\n')
        expect(map.get('src/a.ts')).toEqual({ additions: 12, deletions: 3 })
        expect(map.get('img.png')).toEqual({ additions: 0, deletions: 0 })
    })

    it('rejoins paths that contain tabs', () => {
        const map = parseNumstatMap('1\t0\tdir/with\ttab.txt\n')
        expect(map.get('dir/with\ttab.txt')).toEqual({ additions: 1, deletions: 0 })
    })
})

describe('parseNameStatus', () => {
    it('joins the numstat entries by path and defaults missing stats', () => {
        const stats = new Map([['a.ts', { additions: 5, deletions: 2 }]])
        expect(parseNameStatus('M\ta.ts\nA\tnew.ts\n', stats)).toEqual([
            { path: 'a.ts', status: 'M', additions: 5, deletions: 2 },
            { path: 'new.ts', status: 'A', additions: 0, deletions: 0 },
        ])
    })
})

describe('parseCommitShow', () => {
    const header = (fields: string[]) => `${fields.join(SEP)}${REC}`

    it('reads metadata, message, raw statuses and numstat from one git show', () => {
        const output = [
            header(['abc123', 'Ada', 'ada@example.com', '2026-01-02T03:04:05+07:00', 'p1 p2', 'Merge feature\n\nBody line\n']),
            '',
            ':100644 100644 1111111 2222222 M\tsrc/a.ts',
            ':000000 100644 0000000 3333333 A\tnew file.ts',
            ':100644 000000 4444444 0000000 D\told.ts',
            ':100644 100644 5555555 6666666 M\timg.png',
            '12\t3\tsrc/a.ts',
            '4\t0\tnew file.ts',
            '0\t9\told.ts',
            '-\t-\timg.png',
            '',
        ].join('\n')
        expect(parseCommitShow(output)).toEqual({
            hash: 'abc123',
            author: 'Ada',
            email: 'ada@example.com',
            date: '2026-01-02T03:04:05+07:00',
            parents: ['p1', 'p2'],
            message: 'Merge feature\n\nBody line',
            files: [
                { path: 'src/a.ts', status: 'M', additions: 12, deletions: 3 },
                { path: 'new file.ts', status: 'A', additions: 4, deletions: 0 },
                { path: 'old.ts', status: 'D', additions: 0, deletions: 9 },
                { path: 'img.png', status: 'M', additions: 0, deletions: 0 },
            ],
        })
    })

    it('keeps message lines that look like raw or numstat lines out of the file list', () => {
        const output = `${header(['abc', 'A', 'a@x', 'd', '', ':100644 fake\n1\t2\tnot-a-file\n'])}\n:100644 100644 1 2 M\treal.ts\n1\t2\treal.ts\n`
        const details = parseCommitShow(output)
        expect(details.parents).toEqual([])
        expect(details.message).toBe(':100644 fake\n1\t2\tnot-a-file')
        expect(details.files).toEqual([{ path: 'real.ts', status: 'M', additions: 1, deletions: 2 }])
    })

    it('returns no files for an empty commit', () => {
        expect(parseCommitShow(`${header(['abc', 'A', 'a@x', 'd', 'p', 'empty'])}\n`).files).toEqual([])
    })
})

describe('commitDiffMeta', () => {
    it('flags a binary change from git’s own marker', () => {
        const text = 'diff --git a/a.bin b/a.bin\nindex 1..2 100644\nBinary files a/a.bin and b/a.bin differ\n'
        expect(commitDiffMeta(text, false)).toEqual({ binary: true, image: false })
    })

    it('keeps the image flag for an added or modified image', () => {
        const text = 'diff --git a/i.png b/i.png\nnew file mode 100644\nindex 0..2\nBinary files /dev/null and b/i.png differ\n'
        expect(commitDiffMeta(text, true)).toEqual({ binary: true, image: true })
    })

    it('treats a file the commit deletes as neither image nor binary (no blob at the commit)', () => {
        const text = 'diff --git a/i.png b/i.png\ndeleted file mode 100644\nindex 2..0\nBinary files a/i.png and /dev/null differ\n'
        expect(commitDiffMeta(text, true)).toEqual({ binary: false, image: false })
    })

    it('reports a text diff as not binary, and an svg as an image', () => {
        const text = 'diff --git a/i.svg b/i.svg\nindex 1..2 100644\n--- a/i.svg\n+++ b/i.svg\n@@ -1 +1 @@\n-<svg/>\n+<svg />\n'
        expect(commitDiffMeta(text, true)).toEqual({ binary: false, image: true })
    })

    it('does not mistake a changed line mentioning “Binary files” for the marker', () => {
        const text = 'diff --git a/n.md b/n.md\n@@ -1 +1 @@\n-Binary files are skipped\n+Binary files are shown\n'
        expect(commitDiffMeta(text, false)).toEqual({ binary: false, image: false })
    })
})

describe('parseMergeTreeOutput', () => {
    it('reports a clean merge', () => {
        expect(parseMergeTreeOutput('treeoid\n')).toEqual({ supported: true, fastForward: false, conflicts: [] })
    })

    it('collects --name-only conflict names', () => {
        const stdout = 'treeoid\na.txt\nb.txt\n\nCONFLICT (content): Merge conflict in a.txt\n'
        expect(parseMergeTreeOutput(stdout)).toEqual({ supported: true, fastForward: false, conflicts: ['a.txt', 'b.txt'] })
    })

    it('falls back to CONFLICT message lines when no names were printed', () => {
        const stdout = 'treeoid\n\nCONFLICT (content): Merge conflict in a.txt\n'
        expect(parseMergeTreeOutput(stdout)).toEqual({ supported: true, fastForward: false, conflicts: ['a.txt'] })
    })
})

describe('parseFileHistory', () => {
    it('sums the numstat lines that trail each record', () => {
        const text = [
            `\x1eaaa${SEP}a1${SEP}Ann${SEP}2026-12-04T10:00:00Z${SEP}feat: two`,
            '',
            '18\t3\tsrc/a.ts',
            `\x1ebbb${SEP}b1${SEP}Bob${SEP}2026-12-03T10:00:00Z${SEP}feat: one`,
            '',
            '5\t0\tsrc/old.ts',
            '1\t1\tsrc/a.ts',
        ].join('\n')
        const entries = parseFileHistory(text)
        expect(entries.map(e => [e.shortHash, e.additions, e.deletions])).toEqual([
            ['a1', 18, 3],
            ['b1', 6, 1],
        ])
        expect(entries[0].subject).toBe('feat: two')
    })

    it('leaves the counts null for a binary change', () => {
        const entries = parseFileHistory(`\x1eccc${SEP}c1${SEP}Cy${SEP}2026-12-01T10:00:00Z${SEP}logo\n\n-\t-\tlogo.png`)
        expect(entries[0].additions).toBeNull()
        expect(entries[0].deletions).toBeNull()
    })
})

describe('parseShortStat', () => {
    it('reads files, insertions and deletions', () => {
        expect(parseShortStat(' 3 files changed, 128 insertions(+), 14 deletions(-)\n')).toEqual({ files: 3, additions: 128, deletions: 14 })
    })

    it('handles singular forms and missing parts', () => {
        expect(parseShortStat(' 1 file changed, 1 insertion(+)')).toEqual({ files: 1, additions: 1, deletions: 0 })
        expect(parseShortStat('')).toEqual({ files: 0, additions: 0, deletions: 0 })
    })
})
