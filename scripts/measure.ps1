# What Icynook costs while it runs: processor and memory of its processes, WebView2 included, and of Explorer,
# which answers some of its questions. Reads only, changes nothing. Leave the computer alone while it counts.
# usage: powershell -ExecutionPolicy Bypass -File scripts/measure.ps1 [-Seconds 60]
param([int]$Seconds = 60)

function Family {
    $all = Get-CimInstance Win32_Process
    $ids = @($all | Where-Object Name -eq 'icynook.exe' | ForEach-Object ProcessId)
    if (-not $ids) { throw 'Icynook is not running' }
    # WebView2 starts processes that start others: follow them down.
    do {
        $new = @($all | Where-Object { $ids -contains $_.ParentProcessId -and $ids -notcontains $_.ProcessId -and $_.Name -eq 'msedgewebview2.exe' } | ForEach-Object ProcessId)
        $ids += $new
    } while ($new)
    $all | Where-Object { $ids -contains $_.ProcessId -or $_.Name -eq 'explorer.exe' }
}

# Kernel and user times are counted in tenths of a microsecond.
function Used($p) { ($p.KernelModeTime + $p.UserModeTime) / 1e7 }

$before = @{}
Family | ForEach-Object { $before[$_.ProcessId] = Used $_ }
Start-Sleep -Seconds $Seconds
$memory = @{}
Get-CimInstance Win32_PerfRawData_PerfProc_Process | ForEach-Object { $memory[[uint32]$_.IDProcess] = $_.WorkingSetPrivate }
Family | Where-Object { $before.ContainsKey($_.ProcessId) } | Group-Object Name | ForEach-Object {
    $cpu = ($_.Group | ForEach-Object { (Used $_) - $before[$_.ProcessId] } | Measure-Object -Sum).Sum
    $bytes = ($_.Group | ForEach-Object { $memory[$_.ProcessId] } | Measure-Object -Sum).Sum
    [pscustomobject]@{ Process = $_.Name; Count = $_.Count; 'CPU, % of one core' = [math]::Round(100 * $cpu / $Seconds, 2); 'Private memory, MB' = [math]::Round($bytes / 1MB) }
} | Format-Table -AutoSize
