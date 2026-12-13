# Summarises one bench.ps1 CSV. The output window is taken from the samples themselves (first to last second a git.exe was
# alive), so the spike and Electron are cut the same way.
param([Parameter(Mandatory)] [string] $SamplesFile)

$appRoles = @('app', 'main', 'renderer', 'gpu', 'utility', 'other', 'webview')
$rows = Import-Csv $SamplesFile | ForEach-Object {
    # bench.ps1 files everything below the shell as git; anything else there (vctip.exe lingers under cmd) is shell-child.
    $role = if ($_.role -eq 'git' -and $_.name -ne 'git.exe') { 'shell-child' } else { $_.role }
    [pscustomobject]@{ t = [double]$_.t; pid = $_.pid; role = $role; cpuMs = [double]$_.cpuMs; private = [double]$_.private }
}
$times = $rows.t | Sort-Object -Unique

# CPU % per role per sample: CPU time gained since the previous sample of the same process. A process that first shows up
# mid-run (git) counts its whole CPU time; the first sample of the run has no previous one and is skipped.
$previous = @{}
$lastTime = $null
$perSample = foreach ($time in $times) {
    $cpu = @{}; $mem = @{}
    foreach ($row in $rows | Where-Object t -EQ $time) {
        $gained = if ($previous.ContainsKey($row.pid)) { $row.cpuMs - $previous[$row.pid] } elseif ($lastTime) { $row.cpuMs } else { 0 }
        $previous[$row.pid] = $row.cpuMs
        $cpu[$row.role] = ($cpu[$row.role] ?? 0) + $gained
        $mem[$row.role] = ($mem[$row.role] ?? 0) + $row.private / 1MB
    }
    $span = if ($lastTime) { ($time - $lastTime) * 1000 } else { $null }
    $lastTime = $time
    if (-not $span) { continue }
    $percent = @{}
    foreach ($role in $cpu.Keys) { $percent[$role] = 100 * $cpu[$role] / $span }
    [pscustomobject]@{
        t       = $time
        cpu     = $percent
        mem     = $mem
        appCpu  = ($appRoles | ForEach-Object { $percent[$_] ?? 0 } | Measure-Object -Sum).Sum
        appMem  = ($appRoles | ForEach-Object { $mem[$_] ?? 0 } | Measure-Object -Sum).Sum
        hasGit  = $mem.ContainsKey('git')
    }
}

$gitSamples = $perSample | Where-Object hasGit
$gitStart = ($gitSamples | Select-Object -First 1).t
$gitEnd = ($gitSamples | Select-Object -Last 1).t
$before = $perSample | Where-Object { $_.t -lt $gitStart }
$during = $perSample | Where-Object { $_.t -gt $gitStart -and $_.t -le $gitEnd }
# Drained: the first sample after git ended where the app is back under 5% CPU.
$drained = $perSample | Where-Object { $_.t -gt $gitEnd -and $_.appCpu -lt 5 } | Select-Object -First 1
$after = { param($seconds) $perSample | Where-Object { $_.t -ge $gitEnd + $seconds } | Select-Object -First 1 }

function Format-Average($samples, [string] $role) {
    '{0:N0}%' -f (($samples | ForEach-Object { $_.cpu[$role] ?? 0 } | Measure-Object -Average).Average)
}

$roles = ($perSample | ForEach-Object { $_.cpu.Keys }) | Sort-Object -Unique
Write-Host ''
Write-Host "file: $(Split-Path $SamplesFile -Leaf)"
Write-Host ('git alive {0:N0} s; app back under 5% CPU {1:N0} s after git ended; total {2:N0} s' -f `
    ($gitEnd - $gitStart), ($drained.t - $gitEnd), ($drained.t - $gitStart))
Write-Host ('idle before output: app CPU {0:N1}%, app private {1:N0} MB' -f `
    (($before | Select-Object -Last 3).appCpu | Measure-Object -Average).Average, ($before | Select-Object -Last 1).appMem)
Write-Host ('during output: app CPU avg {0:N0}% (peak {1:N0}%), app private peak {2:N0} MB' -f `
    ($during.appCpu | Measure-Object -Average).Average, ($during.appCpu | Measure-Object -Maximum).Maximum,
    (($perSample | Where-Object { $_.t -ge $gitStart -and $_.t -le $drained.t }).appMem | Measure-Object -Maximum).Maximum)
Write-Host ('  CPU avg per role while git alive: ' + (($roles | ForEach-Object { "$_ $(Format-Average $during $_)" }) -join ', '))
$peakByRole = $roles | ForEach-Object {
    $role = $_
    '{0} {1:N0}' -f $role, (($perSample | Where-Object { $_.t -ge $gitStart -and $_.t -le $drained.t } | ForEach-Object { $_.mem[$role] ?? 0 }) | Measure-Object -Maximum).Maximum
}
Write-Host ('  private peak per role (MB): ' + ($peakByRole -join ', '))
foreach ($seconds in 20, 60) {
    $sample = & $after $seconds
    if ($sample) { Write-Host ('after output +{0}s: app private {1:N0} MB, app CPU {2:N1}%' -f $seconds, $sample.appMem, $sample.appCpu) }
}
