import * as path from 'node:path'

import { capDiffLines, commitDiffMeta, parseDiff } from '../parsers'
import { getRepo } from './repo'
import {
    gitBinaryBuffer,
    looksBinary,
    MAX_SNAPSHOT_BYTES,
    MIME_BY_EXT,
    PREVIEW_MAX_BYTES,
    rawDiffText,
    readBlobUnder,
    toFileContent,
    wholeFileLines,
} from './util'

import type { CommitFileDiff, DiffLine, FileContent, GitImage } from '@shared/types'

/** Commit-browsing slice: per-file diff, meta, image and preview content at a commit. */

const IMAGE_EXTS = ['.png', '.jpg', '.jpeg', '.gif', '.webp', '.bmp', '.ico', '.svg']

/**
 * One file of a commit, diff rows and meta together. The meta is read off the same `git show` output (`commitDiffMeta`) instead
 * of a separate `cat-file` probe. Only an unchanged file falls back to reading the blob, which that snapshot needs anyway.
 */
export async function getCommitFileDiffWithMeta(hash: string, file: string, context?: number, ignoreWhitespace = false): Promise<CommitFileDiff> {
    const { path: p, git: g } = getRepo()
    const image = IMAGE_EXTS.includes(path.extname(file).toLowerCase())
    const unified = `--unified=${context ?? 3}`
    let text = ''
    let whitespaceOnly = false
    try {
        // One spawn: `-m --first-parent` diffs a merge against its first parent and a root commit against the empty tree,
        // so the parent no longer has to be looked up in a separate `git show -s --format=%P` round first.
        const args = ['show', '-m', '--first-parent', '--no-show-signature', unified, '--no-color', '--format=', hash, '--', file]
        ;({ text, whitespaceOnly } = await rawDiffText(g, args, ignoreWhitespace))
    } catch {}
    if (whitespaceOnly) return { lines: [], meta: { binary: false, image } }
    if (text.trim()) return { lines: capDiffLines(parseDiff(text)), meta: commitDiffMeta(text, image) }

    const snapshot = await readBlobUnder(p, `${hash}:${file}`, MAX_SNAPSHOT_BYTES).catch(() => null)
    if (!snapshot) return { lines: [], meta: { binary: false, image: false } }
    const binary = snapshot.buf ? looksBinary(snapshot.buf) : false
    return { lines: wholeFileLines(file, snapshot, 'ctx'), meta: { binary, image } }
}

export async function getCommitFileDiff(hash: string, file: string, context?: number, ignoreWhitespace = false): Promise<DiffLine[]> {
    return (await getCommitFileDiffWithMeta(hash, file, context, ignoreWhitespace)).lines
}

/** One file from a commit to the working tree — the file history's "vs working tree" view. Empty when nothing changed since. */
export async function getFileDiffToWorktree(hash: string, file: string): Promise<DiffLine[]> {
    const { git: g } = getRepo()
    return capDiffLines(parseDiff(await g.raw(['diff', hash, '--unified=3', '--no-color', '--', file])))
}

export async function getCommitImageVersion(hash: string, file: string): Promise<GitImage | null> {
    const { path: p } = getRepo()
    const mime = MIME_BY_EXT[path.extname(file).toLowerCase()] ?? 'application/octet-stream'
    try {
        const snapshot = await gitBinaryBuffer(p, ['cat-file', 'blob', `${hash}:${file}`])
        return snapshot.length ? { mime, data: snapshot } : null
    } catch {
        return null
    }
}

/** Blob content at a commit for read-only preview. */
export async function getCommitFileContent(hash: string, file: string): Promise<FileContent> {
    const { path: p } = getRepo()
    try {
        return toFileContent(await readBlobUnder(p, `${hash}:${file}`, PREVIEW_MAX_BYTES))
    } catch {
        return { content: null, binary: false, tooLarge: false }
    }
}
