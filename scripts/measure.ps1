<#
.SYNOPSIS
  Samples CPU and private memory of a running process and prints a summary.
.EXAMPLE
  # service (installed and running), 30 minutes idle:
  .\scripts\measure.ps1 -Name jonsbo-th-service -DurationSec 1800
.EXAMPLE
  # GUI open on the Device tab:
  .\scripts\measure.ps1 -Name jonsbo-th-gui -DurationSec 300
#>
param(
  [string]$Name = "jonsbo-th-service",
  [int]$DurationSec = 60,
  [int]$IntervalSec = 5,
  [string]$Csv = ""
)
$ErrorActionPreference = "Stop"
$cores = [Environment]::ProcessorCount
$p = Get-Process -Name $Name -ErrorAction Stop | Select-Object -First 1
$rows = @()
$prev = $p.TotalProcessorTime
$end = (Get-Date).AddSeconds($DurationSec)
Write-Host ("host: {0}, {1} logical cores, pid {2}" -f (Get-CimInstance Win32_Processor).Name, $cores, $p.Id)
while ((Get-Date) -lt $end) {
  Start-Sleep -Seconds $IntervalSec
  $p.Refresh()
  $cur = $p.TotalProcessorTime
  $cpu = 100.0 * ($cur - $prev).TotalSeconds / ($IntervalSec * $cores)
  $prev = $cur
  $rows += [pscustomobject]@{
    Time = (Get-Date).ToString("s")
    CpuPercent = [math]::Round($cpu, 3)
    PrivateMB = [math]::Round($p.PrivateMemorySize64 / 1MB, 2)
    WorkingSetMB = [math]::Round($p.WorkingSet64 / 1MB, 2)
    Handles = $p.HandleCount
    Threads = $p.Threads.Count
  }
}
if ($Csv) { $rows | Export-Csv -NoTypeInformation -Path $Csv }
$cpus = $rows.CpuPercent | Measure-Object -Average -Maximum
$priv = $rows.PrivateMB | Measure-Object -Average -Maximum
Write-Host ("samples: {0} over {1}s" -f $rows.Count, $DurationSec)
Write-Host ("CPU %  (of whole machine): avg {0:N3}  max {1:N3}" -f $cpus.Average, $cpus.Maximum)
Write-Host ("Private MB: avg {0:N2}  max {1:N2}" -f $priv.Average, $priv.Maximum)
Write-Host ("Handles {0}, threads {1} (last sample)" -f $rows[-1].Handles, $rows[-1].Threads)
