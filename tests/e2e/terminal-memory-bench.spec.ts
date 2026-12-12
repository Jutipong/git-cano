import * as path from 'node:path'

import { expect, test, type CDPSession, type Page } from '@playwright/test'

import { loadFixtures } from './fixtures'
import { launchApp, type AppHandle } from './launch'

/**
 * Terminal memory benchmark (Windows). Run explicitly after `pnpm build`:
 *   GITCANO_BENCH=1 GITCANO_BENCH_LABEL=<name> pnpm exec playwright test tests/e2e/terminal-memory-bench.spec.ts
 * Streams `git log --stat` of this repo GITCANO_BENCH_LOOPS times (default 20, ~12 MB) through cmd and samples memory per Electron process
 * type (private bytes from `app.getAppMetrics()`) plus the renderer / main JS heaps: the peak during output, then every 5 s for 60 s
 * after it. Options: GITCANO_BENCH_GPU=1 (GPU render), GITCANO_BENCH_EXPOSE_GC=0 (launch without `--expose-gc`),
 * GITCANO_BENCH_SHOT=<png> (screenshot of a Thai echo at the end). Results: docs/terminal-memory.md.
 */
const fx = loadFixtures()
const label = process.env.GITCANO_BENCH_LABEL ?? 'run'
const loops = Number(process.env.GITCANO_BENCH_LOOPS ?? 20)
const repoRoot = path.resolve('.')

test.skip(!process.env.GITCANO_BENCH, 'terminal memory benchmark — set GITCANO_BENCH=1')
test.skip(process.platform !== 'win32', 'drives cmd.exe')
test.setTimeout(600_000)

let handle: AppHandle
let page: Page
let cdp: CDPSession

interface Sample {
    /** Private bytes per Electron process type (Browser = main, Tab = renderer, GPU, Utility), MB. */
    byType: Record<string, number>
    total: number
    rendererHeap: number
    mainHeap: number
}

const mb = (bytes: number) => bytes / 1048576

async function sample(): Promise<Sample> {
    const metrics = await handle.app.evaluate(({ app }) =>
        app.getAppMetrics().map(m => ({ type: m.type, privateKB: m.memory.privateBytes ?? m.memory.workingSetSize }))
    )
    const byType: Record<string, number> = {}
    for (const m of metrics) byType[m.type] = (byType[m.type] ?? 0) + m.privateKB / 1024
    const total = Object.values(byType).reduce((a, b) => a + b, 0)
    const heap = (await cdp.send('Runtime.getHeapUsage')) as { usedSize: number }
    const main = await handle.app.evaluate(() => process.memoryUsage().heapUsed)
    return { byType, total, rendererHeap: mb(heap.usedSize), mainHeap: mb(main) }
}

function report(name: string, s: Sample, extra = ''): void {
    const types = Object.entries(s.byType)
        .map(([type, value]) => `${type}=${value.toFixed(0)}`)
        .join(' ')
    // oxlint-disable-next-line no-console -- benchmark output
    console.log(
        `BENCH[${label}] ${name} total=${s.total.toFixed(0)}MB ${types} rendererHeap=${s.rendererHeap.toFixed(1)} mainHeap=${s.mainHeap.toFixed(1)}${extra}`
    )
}

test.beforeAll(async () => {
    // GITCANO_BENCH_EXPOSE_GC=0 launches without the flag, to check the app's own post-burst GC works in a normal launch.
    const exposeGc = process.env.GITCANO_BENCH_EXPOSE_GC !== '0'
    // GITCANO_BENCH_GPU=1 turns Settings → Rendering to GPU (the Windows default is CPU render).
    const appSettings = process.env.GITCANO_BENCH_GPU === '1' ? { hardwareAcceleration: true } : undefined
    handle = await launchApp([fx.mainRepo], { extraArgs: exposeGc ? ['--js-flags=--expose-gc'] : [], appSettings })
    page = handle.page
    // oxlint-disable-next-line no-console -- benchmark output: a renderer that fails to start shows up here, not as a blank screen
    page.on('pageerror', error => console.log(`PAGEERROR ${error.message}`))
    page.on('console', message => {
        // oxlint-disable-next-line no-console -- benchmark output
        if (message.type() === 'error' || message.type() === 'warning') console.log(`CONSOLE ${message.text()}`)
    })
    cdp = await page.context().newCDPSession(page)
    await page.keyboard.press('Control+,')
    await page.locator('.settings-nav-item', { hasText: 'Terminal' }).click()
    await page.locator('.settings-segmented .segmented-btn', { hasText: 'Command Prompt' }).click()
    await page.locator('.tools-modal .commit-close-btn').click()
})

test.afterAll(async () => {
    await handle?.app.close()
})

/**
 * Watches the shell's output stream rather than the screen: the WebGL renderer paints to a canvas, so there is no DOM text to read.
 * Keeps a short tail so a marker split across two chunks still matches.
 */
async function watchOutput(): Promise<void> {
    await page.evaluate(() => {
        const w = window as unknown as {
            api: { onTerminalData: (cb: (p: { terminalId: string; data: string }) => void) => void }
            __benchId: string
            __benchTail: string
            __benchPrompt: boolean
            __benchDone: boolean
        }
        w.__benchTail = ''
        w.__benchPrompt = false
        w.__benchDone = false
        w.api.onTerminalData(({ terminalId, data }) => {
            w.__benchId = terminalId
            if (data.includes('>')) w.__benchPrompt = true
            const joined = w.__benchTail + data
            if (joined.includes('BENCH-DONE')) w.__benchDone = true
            w.__benchTail = joined.slice(-16)
        })
    })
}

/**
 * Types into the shell through the PTY itself, not the emulator's input element: xterm and ghostty-web take keyboard focus on
 * different elements, and what is measured here is the output side.
 */
async function sendToShell(line: string): Promise<void> {
    await page.evaluate(text => {
        const w = window as unknown as { api: { terminalWrite: (id: string, data: string) => Promise<void> }; __benchId: string }
        return w.api.terminalWrite(w.__benchId, text)
    }, `${line}\r`)
}

const outputDone = () => page.evaluate(() => (window as unknown as { __benchDone: boolean }).__benchDone)

test('terminal memory under heavy output', async () => {
    await watchOutput()
    await page.locator('.graph-terminal-btn').click()
    await expect
        .poll(() => page.evaluate(() => (window as unknown as { __benchPrompt: boolean }).__benchPrompt), { timeout: 30_000 })
        .toBe(true)
    await page.waitForTimeout(5000)
    // DOM renderer = .xterm-rows spans; the WebGL addon swaps them for its own canvases.
    const renderer = await page.locator('.terminal-view:visible').evaluate(el => ({
        domRows: el.querySelectorAll('.xterm-rows').length,
        canvases: [...el.querySelectorAll('canvas')].filter(c => !c.classList.contains('xterm-image-layer')).length,
    }))
    report('terminal-open', await sample(), ` domRows=${renderer.domRows} canvases=${renderer.canvases}`)

    // `^` keeps the echoed command line from matching the marker; only the echo's output prints BENCH-DONE.
    const started = Date.now()
    await sendToShell(`(for /L %i in (1,1,${loops}) do @git -C "${repoRoot}" --no-pager log --stat --color=always) & echo BENCH-^DONE`)

    // Peak per field across 1 s samples until the marker arrives, plus 5 s for xterm to finish parsing and painting the backlog.
    let peak: Sample | null = null
    let doneAt = 0
    for (;;) {
        // oxlint-disable-next-line no-await-in-loop -- sampling loop
        const s = await sample()
        if (!peak) peak = s
        else {
            for (const [type, value] of Object.entries(s.byType)) peak.byType[type] = Math.max(peak.byType[type] ?? 0, value)
            peak.total = Math.max(peak.total, s.total)
            peak.rendererHeap = Math.max(peak.rendererHeap, s.rendererHeap)
            peak.mainHeap = Math.max(peak.mainHeap, s.mainHeap)
        }
        // oxlint-disable-next-line no-await-in-loop -- sampling loop
        if (!doneAt && (await outputDone())) doneAt = Date.now()
        if (doneAt && Date.now() - doneAt >= 5000) break
        // oxlint-disable-next-line no-await-in-loop -- sampling loop
        await page.waitForTimeout(1000)
    }
    report('output-peak', peak!, ` seconds=${((doneAt - started) / 1000).toFixed(1)}`)

    // Timeline after the output ended: when (and whether) each process hands its memory back.
    for (let second = 10; second <= 60; second += 5) {
        // oxlint-disable-next-line no-await-in-loop -- timeline samples
        await page.waitForTimeout(Math.max(0, second * 1000 - (Date.now() - doneAt)))
        // oxlint-disable-next-line no-await-in-loop -- timeline samples
        report(`after-${second}s`, await sample())
    }

    await cdp.send('HeapProfiler.collectGarbage')
    await handle.app.evaluate(() => (globalThis as unknown as { gc?: () => void }).gc?.())
    await page.waitForTimeout(5000)
    report('after-forced-gc', await sample())

    // Thai check: tone marks over upper vowels (ที่ น้ำ), SARA AM (จำ), stacked marks (กิ๊ก). Screenshot to GITCANO_BENCH_SHOT.
    const shot = process.env.GITCANO_BENCH_SHOT
    if (shot) {
        await sendToShell('cls')
        await sendToShell('echo สวัสดี น้ำที่นี่ จำ กิ๊ก ปู่ ฤๅษี')
        await page.waitForTimeout(1500)
        await page.locator('.terminal-view:visible').screenshot({ path: shot })
    }
})
