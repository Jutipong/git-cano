import { execFile } from 'node:child_process'

import { authGitEnv } from '../auth'
import { log, maskUrl } from '../logger'
import { baseEnv, getRepo, getRepoFor, withAuthEnv, withAuthEnvFor } from './repo'
import { hasRemoteCache } from './state'

import type { RemoteTestResult } from '@shared/types'
import type { SimpleGit } from 'simple-git'

/** Remote slice: fetch/push/pull, remote config and connectivity checks. */

export async function fetchAll(): Promise<string> {
    await withAuthEnv(git => git.fetch(['--all', '--tags', '--force', '--prune']))
    return 'Fetch completed'
}

/**
 * --force-with-lease must expect the remote-tracking ref: a remote that moved since the last fetch holds commits the user has not
 * seen, and that rejection is the whole point of the lease. It only misfires when there is nothing to protect — no tracking ref
 * (never fetched) or a remote branch that is gone — so the live tip (one ls-remote) settles exactly those two cases.
 */
async function forceLeaseFlags(remote: string, branch: string, dir?: string): Promise<string[]> {
    const ref = `refs/heads/${branch}`
    const { git: g } = dir ? getRepoFor(dir) : getRepo()
    // null = remote unreachable; '' = the branch does not exist on the remote.
    let live: string | null = null
    try {
        const out = dir
            ? await withAuthEnvFor(dir, git => git.raw(['ls-remote', remote, ref]))
            : await withAuthEnv(git => git.raw(['ls-remote', remote, ref]))
        live = out.trim().split(/\s+/)[0] ?? ''
    } catch {}
    const tracking = await g.raw(['rev-parse', '--verify', '--quiet', `refs/remotes/${remote}/${branch}`]).then(
        out => out.trim(),
        () => ''
    )
    let expected = live ?? ''
    if (live !== '' && tracking) expected = tracking
    return [`--force-with-lease=${ref}:${expected}`]
}

/** Replaces git's bare "(stale info)" with a message that says what happened and what to do next. */
function leaseError(error: unknown, branch: string): Error {
    const message = error instanceof Error ? error.message : String(error)
    if (!message.includes('(stale info)')) return error instanceof Error ? error : new Error(message)
    return new Error(
        `error: Could not force push "${branch}": the remote branch has commits you have not fetched. Fetch, review them, and try again.\n\n${message}`
    )
}

/**
 * Checked-out branch and its upstream from one `for-each-ref` — far cheaper than `git status`, which walks the whole worktree.
 * `%(upstream)` comes from config, so a `[gone]` upstream is still reported, exactly like status' tracking field.
 */
async function headBranch(g: SimpleGit): Promise<{ branch: string; upstream: string } | null> {
    const out = await g.raw(['for-each-ref', '--format=%(HEAD)%00%(refname:lstrip=2)%00%(upstream:lstrip=2)', 'refs/heads'])
    for (const line of out.split('\n')) {
        const [headFlag, branch, upstream = ''] = line.split('\0')
        if (headFlag === '*' && branch) return { branch, upstream }
    }
    return null
}

/** Name of the checked-out branch, or '' on a detached HEAD. */
function currentBranch(g: SimpleGit): Promise<string> {
    return g.raw(['symbolic-ref', '--quiet', '--short', 'HEAD']).then(
        out => out.trim(),
        () => ''
    )
}

export async function push(force = false, dir?: string): Promise<string> {
    const { git: g } = dir ? getRepoFor(dir) : getRepo()
    const authedPush = (args: string[]) => (dir ? withAuthEnvFor(dir, git => git.push(args)) : withAuthEnv(git => git.push(args)))
    // An unborn branch (no commit yet) has no ref for for-each-ref to list, but symbolic-ref still names it.
    const head = (await headBranch(g)) ?? { branch: await currentBranch(g), upstream: '' }
    if (!head.branch) throw new Error('Cannot push a detached HEAD — create a branch first')
    const { branch, upstream: tracking } = head
    try {
        if (tracking) {
            const slash = tracking.indexOf('/')
            const remote = slash > 0 ? tracking.slice(0, slash) : 'origin'
            const remoteBranch = slash > 0 ? tracking.slice(slash + 1) : branch
            const flags = force ? await forceLeaseFlags(remote, remoteBranch, dir) : []
            await authedPush(flags)
        } else {
            const flags = force ? await forceLeaseFlags('origin', branch, dir) : []
            await authedPush(['--set-upstream', 'origin', `refs/heads/${branch}`, ...flags])
        }
    } catch (error) {
        throw leaseError(error, branch)
    }
    return force ? 'Force-pushed successfully' : 'Pushed successfully'
}

export async function pull(rebase = false): Promise<string> {
    const res = await withAuthEnv(git => git.pull([rebase ? '--rebase' : '--no-rebase']))
    return `Pulled (${res.summary.changes} changes)`
}

export async function pushBranch(name: string, force = false): Promise<string> {
    const { git: g } = getRepo()
    let upstream = ''
    try {
        upstream = (await g.raw(['rev-parse', '--abbrev-ref', '--symbolic-full-name', `${name}@{upstream}`])).trim()
    } catch {}
    const runPush = async (args: string[]) => {
        try {
            await withAuthEnv(git => git.push(args))
        } catch (error) {
            throw leaseError(error, name)
        }
    }
    if (upstream) {
        const slash = upstream.indexOf('/')
        const remote = slash > 0 ? upstream.slice(0, slash) : 'origin'
        const remoteBranch = slash > 0 ? upstream.slice(slash + 1) : name
        const flags = force ? await forceLeaseFlags(remote, remoteBranch) : []
        await runPush([remote, `refs/heads/${name}:refs/heads/${remoteBranch}`, ...flags])
        return force ? `${name} force-pushed` : `${name} pushed`
    }
    const flags = force ? await forceLeaseFlags('origin', name) : []
    await runPush(['--set-upstream', 'origin', `refs/heads/${name}`, ...flags])
    return force ? `${name} force-pushed` : `${name} pushed`
}

export async function pullBranch(name: string): Promise<string> {
    const { git: g } = getRepo()
    if ((await currentBranch(g)) === name) {
        const res = await withAuthEnv(git => git.pull(['--no-rebase']))
        return `Pulled (${res.summary.changes} changes)`
    }
    let upstream = ''
    try {
        upstream = (await g.raw(['rev-parse', '--abbrev-ref', '--symbolic-full-name', `${name}@{upstream}`])).trim()
    } catch {}
    if (!upstream) throw new Error(`"${name}" has no upstream; can't pull`)
    const slash = upstream.indexOf('/')
    if (slash <= 0) throw new Error(`Invalid upstream for "${name}": ${upstream}`)
    await withAuthEnv(git => git.fetch([upstream.slice(0, slash), upstream.slice(slash + 1)]))
    const oldTip = (await g.raw(['rev-parse', `refs/heads/${name}`])).trim()
    const fetched = (await g.raw(['rev-parse', 'FETCH_HEAD'])).trim()
    const base = (await g.raw(['merge-base', `refs/heads/${name}`, 'FETCH_HEAD'])).trim()
    if (fetched === oldTip) return `${name} already up to date`
    if (base === oldTip) {
        await g.raw(['update-ref', `refs/heads/${name}`, 'FETCH_HEAD', oldTip])
        return `Pulled ${name} (fast-forwarded)`
    }
    if (base === fetched) return `${name} already up to date`
    throw new Error(`"${name}" diverged from its upstream; refusing to fast-forward`)
}

export async function hasRemote(): Promise<boolean> {
    const { path: p, git: g } = getRepo()
    const cached = hasRemoteCache.get(p)
    if (cached !== undefined) return cached
    const remotes = await g.getRemotes()
    const value = remotes.length > 0
    hasRemoteCache.set(p, value)
    return value
}

export async function listRemotes(): Promise<{ name: string; url: string }[]> {
    const { git: g } = getRepo()
    const remotes = await g.getRemotes(true)
    return remotes.map(r => ({ name: r.name, url: r.refs.fetch || r.refs.push || '' }))
}

export function sshHostFromUrl(url: string): string | null {
    const u = url.trim()
    if (!u) return null
    if (u.startsWith('ssh://')) {
        try {
            return new URL(u).hostname || null
        } catch {
            return null
        }
    }
    // scp-like syntax: git@host:path
    const m = u.match(/^(?:[^@\s]+@)?([A-Za-z0-9._-]+):/)
    if (m && !/^(https?|git|ssh|file)$/i.test(m[1])) return m[1]
    return null
}

/** SSH host for key tests, taken from the active repo's first SSH remote (e.g. `git@gitlab.com:…` → `gitlab.com`); defaults to GitHub. */
export async function sshTestHost(): Promise<string> {
    try {
        const { git: g } = getRepo()
        const remotes = await g.getRemotes(true)
        for (const r of remotes) {
            const host = sshHostFromUrl(r.refs.fetch || r.refs.push || '')
            if (host) return host
        }
    } catch {}
    return 'github.com'
}

export async function addRemote(name: string, url: string): Promise<void> {
    const { path: p, git: g } = getRepo()
    if (!name.trim() || !url.trim()) throw new Error('Name and URL are required')
    await g.raw(['remote', 'add', name.trim(), url.trim()])
    hasRemoteCache.delete(p)
}

export async function setRemoteUrl(name: string, url: string): Promise<void> {
    const { path: p, git: g } = getRepo()
    if (!url.trim()) throw new Error('URL is required')
    await g.raw(['remote', 'set-url', name, url.trim()])
    hasRemoteCache.delete(p)
}

export async function testRemoteUrl(rawUrl: string): Promise<RemoteTestResult> {
    const url = String(rawUrl ?? '').trim()
    if (!url) return { ok: false, message: 'Enter a remote URL first' }
    try {
        await new Promise<void>((resolve, reject) => {
            execFile('git', ['ls-remote', url, 'HEAD'], { timeout: 20_000, env: { ...baseEnv(), ...authGitEnv() } }, err => {
                if (err) reject(new Error(err instanceof Error ? err.message : String(err)))
                else resolve()
            })
        })
        log('info', 'git', `remote url test ok (${maskUrl(url)})`)
        return { ok: true, message: 'Remote URL is reachable' }
    } catch (err) {
        const message = err instanceof Error ? err.message : String(err)
        log('warn', 'git', `remote url test failed (${maskUrl(url)}): ${message.slice(0, 200)}`)
        return { ok: false, message: message.slice(0, 300) }
    }
}
