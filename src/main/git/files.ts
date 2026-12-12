import * as fs from 'node:fs'
import * as path from 'node:path'

import { escapeGitignorePath, parseCheckIgnore } from '../parsers'
import { getRepo, getRepoFor } from './repo'
import { gitBinaryBuffer } from './util'

import type { GitignoreRuleKind, IgnoreRuleResult, IgnoreSource } from '@shared/types'

/** Repository file-list slice: tracked/untracked listing and `.gitignore` rules. */

function parseNulPaths(buffer: Buffer): string[] {
    return buffer.toString('utf8').split('\0').filter(Boolean)
}

export async function listFiles(commitHash?: string): Promise<string[]> {
    const { path: p } = getRepo()
    const args = commitHash
        ? ['ls-tree', '-r', '-z', '--name-only', commitHash]
        : ['ls-files', '-z', '--cached', '--others', '--exclude-standard']
    return parseNulPaths(await gitBinaryBuffer(p, args))
}

/**
 * Ignored working-tree paths. A fully ignored folder is one entry ending in `/`, so `node_modules` is never listed file by file.
 * `git status` rather than `ls-files --directory`: the latter never looks inside an untracked folder that is not itself ignored, so
 * `new-pkg/debug.log` went missing. `--untracked-files=normal` overrides a `status.showUntrackedFiles=all` config, which would list
 * every file inside an ignored folder; `--no-optional-locks` keeps this read-only refresh off `index.lock`.
 */
export async function listIgnored(dir?: string): Promise<string[]> {
    const { path: p } = dir ? getRepoFor(dir) : getRepo()
    const args = ['--no-optional-locks', 'status', '--porcelain=v1', '-z', '--ignored=traditional', '--untracked-files=normal', '--no-renames']
    return parseNulPaths(await gitBinaryBuffer(p, args))
        .filter(entry => entry.startsWith('!! '))
        .map(entry => entry.slice(3))
}

/** One level of an ignored folder, read from disk because git only reports the folder itself. */
export async function listIgnoredFolder(folder: string, dir?: string): Promise<string[]> {
    const { path: p } = dir ? getRepoFor(dir) : getRepo()
    const relative = normalizeGitignorePath(p, folder)
    let entries: fs.Dirent[]
    try {
        entries = await fs.promises.readdir(path.join(p, relative), { withFileTypes: true })
    } catch (err) {
        // An opened folder can be deleted before the next refresh.
        if ((err as NodeJS.ErrnoException).code === 'ENOENT') return []
        throw err
    }
    return entries.filter(entry => entry.name !== '.git').map(entry => `${relative}/${entry.name}${entry.isDirectory() ? '/' : ''}`)
}

export async function getIgnoreSource(file: string, dir?: string): Promise<IgnoreSource | null> {
    const { git: g } = dir ? getRepoFor(dir) : getRepo()
    // `check-ignore` exits 1 with no output when nothing matches, which simple-git resolves as an empty string.
    return parseCheckIgnore(await g.raw(['-c', 'core.quotepath=false', 'check-ignore', '-v', '--', file]))
}

function normalizeGitignorePath(repoRoot: string, target: string): string {
    // Never trim the path itself: a leading space is part of the file name.
    if (!target.trim() || /[\0\r\n]/.test(target)) throw new Error('A file or directory path is required')
    const resolved = path.resolve(repoRoot, target)
    const relative = path.relative(repoRoot, resolved)
    if (!relative || relative === '..' || relative.startsWith(`..${path.sep}`) || path.isAbsolute(relative)) {
        throw new Error('The path must be inside the repository')
    }
    return relative.split(path.sep).join('/')
}

async function addGitignoreRule(target: string, kind: GitignoreRuleKind, dir?: string): Promise<IgnoreRuleResult> {
    const { git: g } = dir ? getRepoFor(dir) : getRepo()
    const repoRoot = (await g.revparse(['--show-toplevel'])).trim()
    let rule: string
    if (kind === 'extension') {
        const extension = target.replace(/^\*/, '')
        if (!/^\.[^/]+$/.test(extension)) {
            throw new Error('Enter an extension such as .log')
        }
        rule = `*${escapeGitignorePath(extension)}`
    } else if (kind === 'file') {
        rule = `/${escapeGitignorePath(normalizeGitignorePath(repoRoot, target))}`
    } else if (kind === 'directory') {
        rule = `/${escapeGitignorePath(normalizeGitignorePath(repoRoot, target))}/`
    } else {
        throw new Error('Invalid gitignore rule type')
    }

    const ignoreFile = path.join(repoRoot, '.gitignore')
    let existing = ''
    try {
        existing = await fs.promises.readFile(ignoreFile, 'utf8')
    } catch (err) {
        if ((err as NodeJS.ErrnoException).code !== 'ENOENT') throw err
    }
    const existingRules = existing.split(/\r?\n/).map(line => line.trim())
    if (existingRules.includes(rule)) return { rule, added: false }

    const eol = existing.includes('\r\n') ? '\r\n' : '\n'
    const prefix = existing.length === 0 ? '' : existing.endsWith('\n') ? '' : eol
    // Append only: rewriting the decoded text would corrupt existing lines that are not UTF-8.
    await fs.promises.appendFile(ignoreFile, `${prefix}${rule}${eol}`, 'utf8')
    return { rule, added: true }
}

export function addIgnoreRule(rule: string, dir?: string): Promise<IgnoreRuleResult> {
    if (!rule.trim() || /[\0\r\n]/.test(rule)) throw new Error('A gitignore rule is required')
    if (rule.startsWith('*.')) return addGitignoreRule(rule, 'extension', dir)
    if (rule.endsWith('/')) return addGitignoreRule(rule.slice(0, -1), 'directory', dir)
    return addGitignoreRule(rule.replace(/^\//, ''), 'file', dir)
}
