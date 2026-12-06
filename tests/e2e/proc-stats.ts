import { execFileSync } from 'node:child_process'
import * as fs from 'node:fs'
import * as os from 'node:os'
import * as path from 'node:path'

/**
 * OS-level memory/CPU of a whole app (root process + every descendant), so Electron and Tauri can be compared on the same yardstick. macOS
 * reports `footprint` (what Activity Monitor shows as "Memory"); Windows reports private bytes; Linux RSS.
 *
 * WKWebView's helpers (`com.apple.WebKit.*`) are XPC services parented to launchd, not to the app, so callers pass them in via `extraPids`
 * (see `newWebKitPids`).
 */
export interface ProcStats {
    /** Total memory across the process set, in MiB. */
    memoryMB: number
    /** Cumulative CPU time across the process set, in seconds. */
    cpuSeconds: number
    processCount: number
}

interface Row {
    pid: number
    ppid: number
    cpuSeconds: number
    name: string
}

/** `[[dd-]hh:]mm:ss[.cc]` (ps `time`) → seconds. */
function parsePsTime(value: string): number {
    const [dayPart, rest] = value.includes('-') ? value.split('-') : ['0', value]
    const parts = rest.split(':').map(Number)
    while (parts.length < 3) parts.unshift(0)
    return Number(dayPart) * 86400 + parts[0] * 3600 + parts[1] * 60 + parts[2]
}

function listProcesses(): Row[] {
    if (process.platform === 'win32') {
        const json = execFileSync(
            'powershell.exe',
            [
                '-NoProfile',
                '-Command',
                'Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,KernelModeTime,UserModeTime | ConvertTo-Json -Compress',
            ],
            { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 }
        )
        const rows = JSON.parse(json) as {
            ProcessId: number
            ParentProcessId: number
            Name: string
            KernelModeTime: number
            UserModeTime: number
        }[]
        return rows.map(r => ({
            pid: r.ProcessId,
            ppid: r.ParentProcessId,
            name: r.Name,
            // 100-ns ticks
            cpuSeconds: (Number(r.KernelModeTime) + Number(r.UserModeTime)) / 1e7,
        }))
    }
    const out = execFileSync('ps', ['-A', '-o', 'pid=,ppid=,time=,comm='], { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 })
    return out
        .split('\n')
        .map(line => line.trim().match(/^(\d+)\s+(\d+)\s+(\S+)\s+(.*)$/))
        .filter((m): m is RegExpMatchArray => !!m)
        .map(m => ({ pid: Number(m[1]), ppid: Number(m[2]), cpuSeconds: parsePsTime(m[3]), name: m[4] }))
}

function descendants(rows: Row[], rootPid: number): Set<number> {
    const children = new Map<number, number[]>()
    for (const r of rows) {
        const list = children.get(r.ppid) ?? []
        list.push(r.pid)
        children.set(r.ppid, list)
    }
    const result = new Set<number>([rootPid])
    const queue = [rootPid]
    while (queue.length) {
        const pid = queue.shift()!
        for (const child of children.get(pid) ?? []) {
            if (!result.has(child)) {
                result.add(child)
                queue.push(child)
            }
        }
    }
    return result
}

/** WebKit XPC helper pids currently alive (macOS only). Snapshot before launch, diff after, to attribute them to the app. */
export function webKitPids(): Set<number> {
    if (process.platform !== 'darwin') return new Set()
    return new Set(
        listProcesses()
            .filter(r => r.name.includes('com.apple.WebKit.'))
            .map(r => r.pid)
    )
}

function memoryMB(pids: number[]): number {
    if (process.platform === 'darwin') {
        const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'git-cano-fp-')), 'fp.json')
        const args = ['-f', 'bytes', '-j', file]
        for (const pid of pids) args.push('-p', String(pid))
        try {
            execFileSync('footprint', args, { stdio: 'ignore' })
            const data = JSON.parse(fs.readFileSync(file, 'utf8')) as { 'total footprint': number }
            return data['total footprint'] / 1048576
        } finally {
            fs.rmSync(path.dirname(file), { recursive: true, force: true })
        }
    }
    if (process.platform === 'win32') {
        const json = execFileSync(
            'powershell.exe',
            [
                '-NoProfile',
                '-Command',
                `(Get-Process -Id ${pids.join(',')} -ErrorAction SilentlyContinue | Measure-Object PrivateMemorySize64 -Sum).Sum`,
            ],
            { encoding: 'utf8' }
        )
        return Number(json.trim()) / 1048576
    }
    const out = execFileSync('ps', ['-o', 'rss=', '-p', pids.join(',')], { encoding: 'utf8' })
    return (
        out
            .split('\n')
            .map(Number)
            .filter(n => !Number.isNaN(n))
            .reduce((a, b) => a + b, 0) / 1024
    )
}

/** Memory + cumulative CPU of `rootPid`'s process tree plus any `extraPids` that are still alive. */
export function procStats(rootPid: number, extraPids: Iterable<number> = []): ProcStats {
    const rows = listProcesses()
    const alive = new Set(rows.map(r => r.pid))
    const set = descendants(rows, rootPid)
    for (const pid of extraPids) if (alive.has(pid)) set.add(pid)
    const pids = [...set].filter(pid => alive.has(pid))
    const cpuSeconds = rows.filter(r => set.has(r.pid)).reduce((sum, r) => sum + r.cpuSeconds, 0)
    return { memoryMB: memoryMB(pids), cpuSeconds, processCount: pids.length }
}

/** Average CPU % (100 = one full core) of the process set over `ms` of wall time. */
export async function cpuPercentOver(rootPid: number, ms: number, extraPids: Iterable<number> = []): Promise<number> {
    const extras = [...extraPids]
    const before = procStats(rootPid, extras).cpuSeconds
    await new Promise(resolve => setTimeout(resolve, ms))
    const after = procStats(rootPid, extras).cpuSeconds
    return ((after - before) / (ms / 1000)) * 100
}
