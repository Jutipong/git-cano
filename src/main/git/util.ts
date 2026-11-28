import { execFile, spawn } from 'node:child_process'
import * as fs from 'node:fs'
import * as path from 'node:path'

import { textToDiffLines } from '../parsers'

import type { DiffLine, FileContent } from '@shared/types'
import type { SimpleGit } from 'simple-git'

/** Shared low-level git/fs helpers used by more than one feature slice. No feature logic lives here. */

export const MIME_BY_EXT: Record<string, string> = {
    '.png': 'image/png',
    '.jpg': 'image/jpeg',
    '.jpeg': 'image/jpeg',
    '.gif': 'image/gif',
    '.webp': 'image/webp',
    '.bmp': 'image/bmp',
    '.ico': 'image/x-icon',
    '.svg': 'image/svg+xml',
}

export function gitBinaryBuffer(cwd: string, args: string[]): Promise<Buffer> {
    return new Promise((resolve, reject) => {
        execFile('git', args, { cwd, encoding: 'buffer', maxBuffer: 64 * 1024 * 1024 }, (err, stdout) => {
            if (err) reject(err)
            else resolve(stdout as Buffer)
        })
    })
}

/** Bytes probed for a NUL byte to call content binary (git's own heuristic window). */
const BINARY_PROBE_BYTES = 8000

export function looksBinary(buf: Buffer): boolean {
    return buf.subarray(0, BINARY_PROBE_BYTES).includes(0)
}

/** Reads only the probe window — a multi-GB untracked file must not be pulled into memory just to be called binary. */
export function isBinaryFile(repoPath: string, file: string): boolean {
    let fd: number | null = null
    try {
        fd = fs.openSync(path.join(repoPath, file), 'r')
        const head = Buffer.alloc(BINARY_PROBE_BYTES)
        const bytesRead = fs.readSync(fd, head, 0, BINARY_PROBE_BYTES, 0)
        return looksBinary(head.subarray(0, bytesRead))
    } catch {
        return false
    } finally {
        if (fd !== null) fs.closeSync(fd)
    }
}

/** First bytes of a blob spec (`<rev>:<path>`, `:<path>`) for the binary probe; git is stopped once the window is filled. */
export function gitBlobHead(cwd: string, spec: string): Promise<Buffer> {
    return new Promise((resolve, reject) => {
        const child = spawn('git', ['cat-file', 'blob', spec], { cwd })
        const chunks: Buffer[] = []
        let size = 0
        child.stdout.on('data', (chunk: Buffer) => {
            if (size >= BINARY_PROBE_BYTES) return
            chunks.push(chunk)
            size += chunk.length
            if (size >= BINARY_PROBE_BYTES) child.kill()
        })
        child.on('error', reject)
        child.on('close', code => {
            if (code === 0 || size >= BINARY_PROBE_BYTES) resolve(Buffer.concat(chunks).subarray(0, BINARY_PROBE_BYTES))
            else reject(new Error(`git cat-file blob ${spec} failed`))
        })
    })
}

/** A blob/file read only when it fits the limit: `buf` is null when it is bigger (its size is still reported). */
export interface SizedRead {
    size: number
    buf: Buffer | null
}

/** Reads a blob spec only when it is at most `maxBytes`; null when the spec doesn't resolve. */
export async function readBlobUnder(cwd: string, spec: string, maxBytes: number): Promise<SizedRead | null> {
    let size: number
    try {
        size = Number((await gitBinaryBuffer(cwd, ['cat-file', '-s', spec])).toString().trim())
    } catch {
        return null
    }
    if (size > maxBytes) return { size, buf: null }
    return { size, buf: await gitBinaryBuffer(cwd, ['cat-file', 'blob', spec]) }
}

/** Reads a working-tree file only when it is at most `maxBytes`; null when it can't be read. */
export async function readFileUnder(absPath: string, maxBytes: number): Promise<SizedRead | null> {
    try {
        const { size } = await fs.promises.stat(absPath)
        if (size > maxBytes) return { size, buf: null }
        return { size, buf: await fs.promises.readFile(absPath) }
    } catch {
        return null
    }
}

export async function isUntracked(g: SimpleGit, file: string): Promise<boolean> {
    try {
        const out = await g.raw(['status', '--porcelain', '--', file])
        return out.trimStart().startsWith('??')
    } catch {
        return false
    }
}

/**
 * Runs a `git diff` / `git show` whose `args` end in `-- <file>`. With `ignoreWhitespace` it adds `-w`; when that output is empty but the
 * plain one is not, the file differs only in whitespace and `whitespaceOnly` is set, so callers do not mistake it for an unchanged file
 * and fall back to the whole-file snapshot.
 */
export async function rawDiffText(
    g: SimpleGit,
    args: string[],
    ignoreWhitespace: boolean
): Promise<{ text: string; whitespaceOnly: boolean }> {
    if (!ignoreWhitespace) return { text: await g.raw(args), whitespaceOnly: false }
    const separator = args.lastIndexOf('--')
    const text = await g.raw([...args.slice(0, separator), '--ignore-all-space', ...args.slice(separator)])
    if (text.trim()) return { text, whitespaceOnly: false }
    return { text, whitespaceOnly: (await g.raw(args)).trim() !== '' }
}

/**
 * Whole-file views (unchanged-file snapshots, untracked/added files) are not rendered past this size: the 20k-line cap bounds the payload,
 * but reading and splitting a huge file to reach it would still spike main-process memory.
 */
export const MAX_SNAPSHOT_BYTES = 8 * 1024 * 1024

/** Shared whole-file rendering for the workdir/commit/stash fallbacks: too-large / binary markers, else capped text lines. */
export function wholeFileLines(file: string, read: SizedRead, kind: 'ctx' | 'add'): DiffLine[] {
    if (!read.buf) {
        const megabytes = (read.size / (1024 * 1024)).toFixed(1)
        return [{ type: 'meta', oldNo: null, newNo: null, text: `File ${file} is too large to display (${megabytes} MB)` }]
    }
    if (looksBinary(read.buf)) return [{ type: 'meta', oldNo: null, newNo: null, text: `Binary file ${file} not shown` }]
    return textToDiffLines(file, read.buf.toString('utf8'), kind)
}

/** Resolves the actual git dir — handles linked worktrees where `.git` is a pointer file. */
export function resolveGitDir(dir: string): string {
    const dotGit = path.join(dir, '.git')
    try {
        if (fs.existsSync(dotGit) && fs.statSync(dotGit).isFile()) {
            const match = /^gitdir:\s*(.+)$/m.exec(fs.readFileSync(dotGit, 'utf8'))
            if (match) return path.resolve(dir, match[1].trim())
        }
    } catch {}
    return dotGit
}

/** The repo's `.git` path when it exists, else the repo path itself (bare-ish layouts). */
export function gitDirFor(repoPath: string): string {
    return fs.existsSync(path.join(repoPath, '.git')) ? path.join(repoPath, '.git') : repoPath
}

/** Max bytes read for read-only preview (markdown / JSON) — larger files report tooLarge. */
export const PREVIEW_MAX_BYTES = 1024 * 1024

/** Preview content from a read made with PREVIEW_MAX_BYTES (`readBlobUnder` / `readFileUnder`) — oversized files are never read. */
export function toFileContent(read: SizedRead | null): FileContent {
    if (!read) return { content: null, binary: false, tooLarge: false }
    if (!read.buf) return { content: null, binary: false, tooLarge: true }
    if (looksBinary(read.buf)) return { content: null, binary: true, tooLarge: false }
    return { content: read.buf.toString('utf8'), binary: false, tooLarge: false }
}
