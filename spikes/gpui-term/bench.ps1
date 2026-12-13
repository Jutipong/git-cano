# Samples CPU and memory once a second for every process of one terminal run, grouped by role, then prints a summary.
#
#   pwsh bench.ps1 -Mode gpui      # spike with its GPUI window
#   pwsh bench.ps1 -Mode headless  # spike, parse only (no window)
#   pwsh bench.ps1 -Mode electron  # the app's own terminal, driven by tests/e2e/terminal-memory-bench.spec.ts (run `pnpm build` first)
#   pwsh bench.ps1 -Mode tauri     # the Tauri release build, driven over CDP by tauri-driver.mjs (`pnpm tauri build --no-bundle` first)
#
# All modes run the same workload: cmd.exe streams `git log --stat --color=always` of the repo -Loops times.
# Groups: app (spike) / main, renderer, gpu, utility (Electron; Tauri's backend is main) / webview (WebView2's browser process) /
# conhost (ConPTY) / shell (cmd) / git.
# CPU 100% = one core. Memory = private bytes (as docs/terminal-memory.md) and working set.
param(
    [Parameter(Mandatory)] [ValidateSet('gpui', 'headless', 'electron', 'tauri')] [string] $Mode,
    [string] $Label = $Mode,
    [int] $Loops = 20,
    [string] $Repo = (Resolve-Path "$PSScriptRoot\..\..").Path,
    [string] $OutDir = "$PSScriptRoot\results"
)

$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $OutDir | Out-Null
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$samplesFile = Join-Path $OutDir "$Label-$stamp.csv"

function Get-Role([string] $name, [string] $commandLine, [bool] $underShell) {
    # Only what the terminal's shell runs counts as the workload; git the app runs itself (status, watcher) is app-child.
    if ($name -notmatch '^(gpui-term|git-cano|electron|msedgewebview2|conhost|OpenConsole|cmd)\.exe$' -and -not $underShell) {
        return 'app-child'
    }
    switch -Regex ($name) {
        '^gpui-term\.exe$' { return 'app' }
        '^git-cano\.exe$' { return 'main' }
        '^(electron|msedgewebview2)\.exe$' {
            if ($commandLine -match '--type=renderer') { return 'renderer' }
            if ($commandLine -match '--type=gpu-process') { return 'gpu' }
            if ($commandLine -match '--type=utility') { return 'utility' }
            if ($commandLine -match '--type=') { return 'other' }
            if ($name -eq 'msedgewebview2.exe') { return 'webview' }
            return 'main'
        }
        '^(conhost|OpenConsole)\.exe$' { return 'conhost' }
        '^cmd\.exe$' { return 'shell' }
        default { return 'git' }
    }
}

# The run's processes: the roots plus every descendant.
function Get-RunProcesses([scriptblock] $isRoot) {
    $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CommandLine
    $children = $all | Group-Object ParentProcessId -AsHashTable -AsString
    $queue = [System.Collections.Generic.Queue[object]]::new()
    $all | Where-Object $isRoot | ForEach-Object { $queue.Enqueue($_) }
    $found = @()
    while ($queue.Count -gt 0) {
        $proc = $queue.Dequeue()
        $found += $proc
        $kids = $children["$($proc.ProcessId)"]
        if ($kids) { $kids | ForEach-Object { $queue.Enqueue($_) } }
    }
    return $found
}

if ($Mode -eq 'electron') {
    if (Get-Process electron -ErrorAction SilentlyContinue) { throw 'close other Electron processes first' }
    $env:GITCANO_BENCH = '1'
    $env:GITCANO_BENCH_LABEL = $Label
    $env:GITCANO_BENCH_LOOPS = "$Loops"
    $runner = Start-Process pwsh -ArgumentList '-NoProfile', '-Command', 'pnpm exec playwright test tests/e2e/terminal-memory-bench.spec.ts' `
        -WorkingDirectory $Repo -PassThru -RedirectStandardOutput (Join-Path $OutDir "$Label-$stamp-playwright.txt")
    # Electron's main process is the electron.exe whose parent is not electron.exe.
    $electronIds = { (Get-Process electron -ErrorAction SilentlyContinue).Id }
    $isRoot = { $_.Name -eq 'electron.exe' -and (& $electronIds) -notcontains $_.ParentProcessId }.GetNewClosure()
    $isRunning = { -not $runner.HasExited }.GetNewClosure()
} elseif ($Mode -eq 'tauri') {
    if (Get-Process git-cano -ErrorAction SilentlyContinue) { throw 'close other git-cano processes first' }
    $runner = Start-Process node -ArgumentList "`"$PSScriptRoot\tauri-driver.mjs`"", "`"$Repo`"", "$Loops" `
        -WorkingDirectory $Repo -PassThru -RedirectStandardOutput (Join-Path $OutDir "$Label-$stamp-events.txt") `
        -RedirectStandardError (Join-Path $OutDir "$Label-$stamp-driver-err.txt")
    $isRoot = { $_.Name -eq 'git-cano.exe' }
    $isRunning = { -not $runner.HasExited }.GetNewClosure()
} else {
    $exe = Join-Path $PSScriptRoot 'target\release\gpui-term.exe'
    $arguments = @('--loops', "$Loops", '--repo', "`"$Repo`"")
    if ($Mode -eq 'headless') { $arguments += '--headless' }
    $app = Start-Process $exe -ArgumentList $arguments -PassThru -RedirectStandardOutput (Join-Path $OutDir "$Label-$stamp-events.txt")
    $isRoot = { $_.ProcessId -eq $app.Id }.GetNewClosure()
    $isRunning = { -not $app.HasExited }.GetNewClosure()
}

$started = Get-Date
$rows = [System.Collections.Generic.List[object]]::new()
while (& $isRunning) {
    $now = ((Get-Date) - $started).TotalSeconds
    $runProcesses = Get-RunProcesses $isRoot
    $byId = @{}
    $runProcesses | ForEach-Object { $byId["$($_.ProcessId)"] = $_ }
    foreach ($proc in $runProcesses) {
        # Walks up the run's tree: anything below cmd.exe (git, and the git a git.exe shim starts) belongs to the shell.
        $underShell = $false
        $ancestor = $byId["$($proc.ParentProcessId)"]
        while ($ancestor -and -not $underShell) {
            $underShell = $ancestor.Name -eq 'cmd.exe'
            $ancestor = $byId["$($ancestor.ParentProcessId)"]
        }
        $live = Get-Process -Id $proc.ProcessId -ErrorAction SilentlyContinue
        if (-not $live) { continue }
        $rows.Add([pscustomobject]@{
            t       = [math]::Round($now, 2)
            pid     = $proc.ProcessId
            name    = $proc.Name
            role    = Get-Role $proc.Name $proc.CommandLine $underShell
            cpuMs   = [math]::Round($live.TotalProcessorTime.TotalMilliseconds)
            private = $live.PrivateMemorySize64
            ws      = $live.WorkingSet64
        })
    }
    Start-Sleep -Milliseconds 1000
}
$rows | Export-Csv $samplesFile
Write-Host "samples: $samplesFile"
& "$PSScriptRoot\summarize.ps1" -SamplesFile $samplesFile
