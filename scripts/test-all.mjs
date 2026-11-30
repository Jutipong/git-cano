import { spawn } from 'node:child_process'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
// pnpm is a .cmd shim on Windows, which only spawns through a shell.
const shell = process.platform === 'win32'

const tasks = [
    { name: 'oxlint', args: ['exec', 'oxlint', '.'] },
    { name: 'styles', args: ['run', 'check:styles'] },
    { name: 'typecheck', args: ['run', 'typecheck'] },
    { name: 'unit', args: ['run', 'test:unit'] },
    { name: 'e2e', args: ['run', 'test:e2e'] },
]

function runTask(task) {
    return new Promise(resolve => {
        const startedAt = Date.now()
        let settled = false
        const finish = ok => {
            if (settled) return
            settled = true
            const seconds = ((Date.now() - startedAt) / 1000).toFixed(1)
            process.stdout.write(`${ok ? '✔' : '✖'} ${task.name} (${seconds}s)\n`)
            resolve({ name: task.name, ok })
        }
        process.stdout.write(`▶ ${task.name}\n`)
        const child = spawn('pnpm', task.args, { cwd: root, shell, stdio: 'inherit' })
        child.on('error', error => {
            process.stderr.write(`✖ ${task.name}: ${error.message}\n`)
            finish(false)
        })
        child.on('close', code => finish(code === 0))
    })
}

const startedAt = Date.now()
const results = await Promise.all(tasks.map(runTask))
const failed = results.filter(result => !result.ok)
const seconds = ((Date.now() - startedAt) / 1000).toFixed(1)

if (failed.length) {
    process.stderr.write(`\n✖ ${failed.length} check(s) failed: ${failed.map(result => result.name).join(', ')} (${seconds}s)\n`)
    process.exitCode = 1
} else {
    process.stdout.write(`\n✔ all checks passed (${seconds}s)\n`)
}
