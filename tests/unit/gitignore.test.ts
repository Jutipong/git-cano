import * as fs from 'node:fs'
import * as os from 'node:os'
import * as path from 'node:path'

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { addIgnoreRule } from '../../src/main/git/files'
import { buildTree } from '../../src/renderer/src/utils/fileTree'

let repoRoot = ''

// The real kernel pulls in Electron; writing a rule only needs the repo root.
vi.mock('../../src/main/git/repo', () => {
    const getRepo = () => ({ git: { revparse: () => Promise.resolve(`${repoRoot}\n`) } })
    return { getRepo, getRepoFor: getRepo }
})
vi.mock('../../src/main/git/util', () => ({ gitBinaryBuffer: vi.fn() }))

const ignoreFile = () => path.join(repoRoot, '.gitignore')
const readIgnore = () => fs.readFileSync(ignoreFile(), 'utf8')

describe('addIgnoreRule', () => {
    beforeEach(() => {
        repoRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'git-cano-ignore-'))
    })
    afterEach(() => {
        fs.rmSync(repoRoot, { recursive: true, force: true })
    })

    it('appends with the line ending the file already uses', async () => {
        fs.writeFileSync(ignoreFile(), 'node_modules\r\nout')
        await addIgnoreRule('src/a.log')
        expect(readIgnore()).toBe('node_modules\r\nout\r\n/src/a.log\r\n')
    })

    it('leaves the bytes of a non-UTF-8 file untouched', async () => {
        const original = Buffer.from([0x23, 0x20, 0xa1, 0xd2, 0x0a])
        fs.writeFileSync(ignoreFile(), original)
        await addIgnoreRule('*.log')
        expect(fs.readFileSync(ignoreFile())).toEqual(Buffer.concat([original, Buffer.from('*.log\n')]))
    })

    it('reports a rule that is already listed without writing it again', async () => {
        fs.writeFileSync(ignoreFile(), '*.log\n!keep.log\n')
        expect(await addIgnoreRule('*.log')).toEqual({ rule: '*.log', added: false })
        expect(readIgnore()).toBe('*.log\n!keep.log\n')
    })

    it.each(['*.c++', '*.bak~', '*.ไทย'])('accepts the extension rule %s', async rule => {
        expect(await addIgnoreRule(rule)).toEqual({ rule, added: true })
    })

    it('escapes glob characters in an extension', async () => {
        expect((await addIgnoreRule('*.a[1]')).rule).toBe('*.a\\[1\\]')
    })

    it('keeps a leading space in a file name', async () => {
        expect((await addIgnoreRule(' lead.txt')).rule).toBe('/ lead.txt')
    })

    it('rejects a blank rule and a path outside the repository', async () => {
        expect(() => addIgnoreRule('   ')).toThrow('A gitignore rule is required')
        await expect(addIgnoreRule('../outside.txt')).rejects.toThrow('inside the repository')
    })
})

describe('buildTree with folder entries', () => {
    it('keeps a path ending in a slash as one leaf, sorted with the folders', () => {
        const nodes = buildTree(['a.txt', 'node_modules/', 'src/main.ts'])
        expect(nodes.map(node => [node.name, node.path, node.isDir])).toEqual([
            ['node_modules/', 'node_modules/', false],
            ['src', 'src', true],
            ['a.txt', 'a.txt', false],
        ])
    })
})
