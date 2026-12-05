import * as fs from 'node:fs'
import * as path from 'node:path'

import { escapeGitignorePath } from '../parsers'
import { getRepo, getRepoFor } from './repo'
import { gitBinaryBuffer } from './util'

import type { GitignoreRuleKind, IgnoreRuleResult } from '@shared/types'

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
