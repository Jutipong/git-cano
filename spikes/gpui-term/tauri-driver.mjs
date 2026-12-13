// Drives the Tauri release build (`pnpm tauri build --no-bundle`) through the same terminal workload as
// tests/e2e/terminal-memory-bench.spec.ts, over CDP into the real WebView2 — the e2e target swaps Tauri IPC for a WebSocket
// bridge, which would not measure what this run is about. Started by `bench.ps1 -Mode tauri`; it only drives, bench.ps1 samples.
//
//   node tauri-driver.mjs <repo> <loops>
import { spawn } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

import { chromium } from '@playwright/test'

const [repo, loopsArg] = process.argv.slice(2)
const loops = Number(loopsArg ?? 20)
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..')
const binary = path.join(root, 'src-tauri', 'target', 'release', 'git-cano.exe')
const port = 9333

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
// oxlint-disable-next-line no-console -- bench.ps1 reads these lines from stdout
const log = name => console.log(`EVENT ${name} ${Date.now()}`)

const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'git-cano-bench-data-'))
const webviewDir = fs.mkdtempSync(path.join(os.tmpdir(), 'git-cano-bench-webview-'))
fs.writeFileSync(path.join(dataDir, 'recent.json'), JSON.stringify([repo]))
const app = spawn(binary, [], {
    stdio: 'ignore',
    env: {
        ...process.env,
        GIT_CANO_DATA_DIR: dataDir,
        WEBVIEW2_USER_DATA_FOLDER: webviewDir,
        WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
    },
})

let browser
// oxlint-disable no-await-in-loop -- polling until WebView2 opens its debugging port
for (let attempt = 0; !browser; attempt++) {
    try {
        browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`)
    } catch (error) {
        if (attempt > 100) throw error
        await sleep(300)
    }
}
// oxlint-enable no-await-in-loop
const context = browser.contexts()[0]
const page = context.pages()[0] ?? (await context.waitForEvent('page'))
await page.waitForSelector('.repo-tab', { timeout: 60_000 })

// Same shell as the Electron spec: Settings → Terminal → Command Prompt.
await page.keyboard.press('Control+,')
await page.locator('.settings-nav-item', { hasText: 'Terminal' }).click()
await page.locator('.settings-segmented .segmented-btn', { hasText: 'Command Prompt' }).click()
await page.locator('.tools-modal .commit-close-btn').click()

await page.evaluate(() => {
    window.__benchTail = ''
    window.__benchPrompt = false
    window.__benchDone = false
    window.api.onTerminalData(({ terminalId, data }) => {
        window.__benchId = terminalId
        if (data.includes('>')) window.__benchPrompt = true
        const joined = window.__benchTail + data
        if (joined.includes('BENCH-DONE')) window.__benchDone = true
        window.__benchTail = joined.slice(-16)
    })
})
await page.locator('.graph-terminal-btn').click()
await page.waitForFunction(() => window.__benchPrompt, null, { timeout: 30_000 })
log('prompt')
await sleep(5000)
log('open')
const command = `(for /L %i in (1,1,${loops}) do @git -C "${repo}" --no-pager log --stat --color=always) & echo BENCH-^DONE\r`
await page.evaluate(text => window.api.terminalWrite(window.__benchId, text), command)
log('start')
await page.waitForFunction(() => window.__benchDone, null, { timeout: 600_000, polling: 1000 })
log('done')
await sleep(65_000)
log('end')
await browser.close().catch(() => {})
app.kill()
