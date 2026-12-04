import * as path from 'node:path'

import { capDiffLines, parseDiff } from '../parsers'
import { getRepo } from './repo'
import {
    gitBinaryBuffer,
    gitBlobHead,
    looksBinary,
    MAX_SNAPSHOT_BYTES,
    MIME_BY_EXT,
    PREVIEW_MAX_BYTES,
    rawDiffText,
    readBlobUnder,
    toFileContent,
    wholeFileLines,
} from './util'

import type { DiffLine, DiffMeta, FileContent, GitImage } from '@shared/types'

/** Commit-browsing slice: per-file diff, meta, image and preview content at a commit. */

export async function getCommitFileDiff(hash: string, file: string, context?: number, ignoreWhitespace = false): Promise<DiffLine[]> {
    const { path: p, git: g } = getRepo()
    const unified = `--unified=${context ?? 3}`
    let text = ''
    let whitespaceOnly = false
    try {
        const parents = (await g.raw(['show', '-s', '--format=%P', hash])).trim().split(/\s+/).filter(Boolean)
        const args = parents.length
            ? ['diff', parents[0], hash, unified, '--no-color', '--', file]
            : ['show', unified, '--no-color', '--format=', hash, '--', file]
        ;({ text, whitespaceOnly } = await rawDiffText(g, args, ignoreWhitespace))
    } catch {}
    if (whitespaceOnly) return []
    if (text.trim() || text.includes('Binary files')) return capDiffLines(parseDiff(text))

    const snapshot = await readBlobUnder(p, `${hash}:${file}`, MAX_SNAPSHOT_BYTES).catch(() => null)
    if (!snapshot) return []
    return wholeFileLines(file, snapshot, 'ctx')
}

/** One file from a commit to the working tree — the file history's "vs working tree" view. Empty when nothing changed since. */
export async function getFileDiffToWorktree(hash: string, file: string): Promise<DiffLine[]> {
    const { git: g } = getRepo()
    return capDiffLines(parseDiff(await g.raw(['diff', hash, '--unified=3', '--no-color', '--', file])))
}

export async function getCommitFileMeta(hash: string, file: string): Promise<DiffMeta> {
    const { path: p } = getRepo()
    const IMAGE_EXTS = ['.png', '.jpg', '.jpeg', '.gif', '.webp', '.bmp', '.ico', '.svg']
    const image = IMAGE_EXTS.includes(path.extname(file).toLowerCase())
    try {
        return { binary: looksBinary(await gitBlobHead(p, `${hash}:${file}`)), image }
    } catch {
        return { binary: false, image: false }
    }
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
