<#
.SYNOPSIS
  Dumps the Windows goldens: the golden families whose numbers rest on the C maths
  library's last bit, dumped again with the Python engine on this Windows PC.

.DESCRIPTION
  Run from this repository's build folder on the PC (any current folder works: the
  script finds the repository from its own place):

    powershell -NoProfile -ExecutionPolicy Bypass -File tools\golden\dump-windows.ps1 -ProgramFolder <program folder>

  -ProgramFolder  the AlmostCAM program folder (the one that holds the engine package and
                  the page server module). Only its Python code is imported: every dump
                  runs `python -I -B tools\golden\dump_python.py ... --isolated <scratch>`,
                  which refuses any other read in that folder, any write, move or delete
                  in it, and any listing of its jobs folder; the engine's data, out and
                  temporary files go to a scratch folder under %TEMP% that is deleted at
                  the end, and the engine runs on this repository's neutral standards.
  -Python         the Python to run (default: python).
  -Only           some of the families below (names, comma separated) instead of all.
  -Trace          write no golden: for each family, the round reducing bends'
                  intermediate values (dump_python.py --trace) to trace\py\<name>.json
                  (on Python 3.12's sum, as the goldens are) and trace\py\<name>.native.json
                  (on this Python's own sum), for tools\golden\trace_diff.py against the
                  port's trace\rs\<name>.json (cargo test -p almostcam-engine --test trace
                  -- --ignored). trace\ is not committed.

  A Python older than 3.12 adds floats one after the other in `sum`; 3.12 and newer
  compensate. The goldens (and the port's py_sum) are the 3.12 sum, so dump_python.py
  puts 3.12's sum in place on an older Python (plan section 26).

  Each family's job is a made-up job of tools\golden\jobs. What the Python writes goes to
  crates\engine\tests\golden\windows\<name>.json; on Windows the golden tests read that
  file instead of crates\engine\tests\golden\<name>.json (crate almostcam-golden).
  dump-windows.log in the repository's folder lists what was written (it is not
  committed). The exit code is the number of families that could not be dumped.
#>
param(
    [Parameter(Mandatory = $true)][string]$ProgramFolder,
    [string]$Python = "python",
    [string[]]$Only = @(),
    [switch]$Trace
)

$ErrorActionPreference = "Stop"

# The families that differ on Windows against the Linux goldens (plan section 24.2): the
# golden files their failing tests read.
$Families = @(
    # engine and DXF goldens of the round and oval gap2 families
    "g2_conical_tee", "g2_elliptical_reducer", "g2_offset_reducing_bend",
    "g2_oval_reducer_offset", "g2_oval_shoe", "g2_rect_multi_tap", "g2_reducer_tap",
    "g2_reducing_gore_elbow", "g2_reducing_oval_elbow", "g2_round_multi_tap",
    "g2_round_three_way", "g2_round_to_oval_offset", "g2_round_y_branch",
    "g2_split_cone_holes",
    # the square-to-round notes' fold-back figure
    "g2_s2r_shoed", "g2_s2r_shoed_keys", "g2_s2r_twisted_offset",
    # reducers and flat oval transitions, the item labels, two seam-edge goldens
    "reducers", "item_labels", "seams_tees", "seams_sq_elbows",
    # job_out's coil line, the report pack's sheet cut list
    "job_out_machine", "pack",
    # two page meshes and the corner designer
    "page_mesh_hoods", "page_mesh_branches", "page_notch_preview",
    # two post runs
    "run_coil_files", "run_coil_sheets", "run_round2"
)

if ($Only.Count -gt 0) {
    $Only = @($Only | ForEach-Object { $_ -split "," } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    foreach ($n in $Only) {
        if ($Families -notcontains $n) { throw "-Only: $n is not one of the Windows families" }
    }
    $Families = $Only
}

$Repo = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$Dump = Join-Path $Repo "tools\golden\dump_python.py"
$Jobs = Join-Path $Repo "tools\golden\jobs"
$Shared = Join-Path $Repo "crates\engine\tests\golden"
$Out = Join-Path $Shared "windows"
$Log = Join-Path $Repo "dump-windows.log"
$TraceDir = Join-Path $Repo "trace\py"

if (-not (Test-Path -LiteralPath $Dump -PathType Leaf)) {
    throw "not this repository's build folder: $Dump is missing"
}
if (-not (Test-Path -LiteralPath (Join-Path $ProgramFolder "ductlib\jobrun.py") -PathType Leaf)) {
    throw "-ProgramFolder does not hold the engine package's code (ductlib\jobrun.py)"
}
$Program = (Resolve-Path -LiteralPath $ProgramFolder).Path
if ($Program.TrimEnd('\').ToLowerInvariant() -eq $Repo.TrimEnd('\').ToLowerInvariant()) {
    throw "-ProgramFolder is this repository; give the AlmostCAM program folder"
}
foreach ($n in $Families) {
    if (-not (Test-Path -LiteralPath (Join-Path $Jobs "$n.json") -PathType Leaf)) {
        throw "made-up job tools\golden\jobs\$n.json is missing"
    }
}

$Scratch = Join-Path ([System.IO.Path]::GetTempPath()) ("almostcam-golden-" + $PID)
New-Item -ItemType Directory -Force -Path $Scratch | Out-Null
New-Item -ItemType Directory -Force -Path $Out | Out-Null

function Write-Log([string]$line) {
    Write-Host $line
    Add-Content -LiteralPath $Log -Value $line -Encoding UTF8
}

function Get-Sha([string]$path) {
    (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
}

Set-Content -LiteralPath $Log -Value "dump-windows $(Get-Date -Format s)" -Encoding UTF8
$ErrorActionPreference = "Continue"
$version = (& $Python -I -B -c "import sys, platform; print(sys.version.split()[0], platform.platform())" 2>&1 | Out-String).Trim()
if ($LASTEXITCODE -ne 0) {
    Write-Log "python did not start: $version"
    Remove-Item -LiteralPath $Scratch -Recurse -Force -ErrorAction SilentlyContinue
    exit 100
}
Write-Log "python $version"
Write-Log "head $((& git -C $Repo log -1 --format='%h %s' 2>$null | Out-String).Trim())"
Write-Log "writing $($Families.Count) families to crates\engine\tests\golden\windows"

$failed = 0
$differ = 0
if ($Trace) {
    New-Item -ItemType Directory -Force -Path $TraceDir | Out-Null
    foreach ($n in $Families) {
        foreach ($native in @($false, $true)) {
            $suffix = ""
            $extra = @()
            if ($native) { $suffix = ".native"; $extra = @("--native-sum") }
            $tr = Join-Path $TraceDir "$n$suffix.json"
            $tmp = Join-Path $Scratch "$n$suffix.json"
            $err = Join-Path $Scratch "$n$suffix.err"
            $work = Join-Path $Scratch "$n$suffix"
            & $Python -I -B $Dump $Program (Join-Path $Jobs "$n.json") $tmp --isolated $work --trace $tr @extra 2> $err | Out-Null
            if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $tr -PathType Leaf)) {
                $why = ""
                if (Test-Path -LiteralPath $err) { $why = (Get-Content -LiteralPath $err -Tail 3) -join " / " }
                Write-Log ("FAILED  trace {0}{1}  exit {2}  {3}" -f $n, $suffix, $LASTEXITCODE, $why)
                $failed++
                continue
            }
            Write-Log ("traced  trace\py\{0}{1}.json  {2} bytes" -f $n, $suffix, (Get-Item -LiteralPath $tr).Length)
        }
    }
    Remove-Item -LiteralPath $Scratch -Recurse -Force -ErrorAction SilentlyContinue
    Write-Log ("done: traces of {0} families, {1} failed" -f $Families.Count, $failed)
    exit $failed
}
foreach ($n in $Families) {
    $tmp = Join-Path $Scratch "$n.json"
    $err = Join-Path $Scratch "$n.err"
    $work = Join-Path $Scratch $n
    $started = Get-Date
    & $Python -I -B $Dump $Program (Join-Path $Jobs "$n.json") $tmp --isolated $work 2> $err | Out-Null
    $code = $LASTEXITCODE
    $secs = [int]((Get-Date) - $started).TotalSeconds
    if ($code -ne 0 -or -not (Test-Path -LiteralPath $tmp -PathType Leaf)) {
        $why = ""
        if (Test-Path -LiteralPath $err) { $why = (Get-Content -LiteralPath $err -Tail 3) -join " / " }
        Write-Log ("FAILED  {0}  exit {1}  {2}" -f $n, $code, $why)
        $failed++
        continue
    }
    $dest = Join-Path $Out "$n.json"
    Move-Item -LiteralPath $tmp -Destination $dest -Force
    $sha = Get-Sha $dest
    $same = "differs from"
    if ((Get-Sha (Join-Path $Shared "$n.json")) -eq $sha) { $same = "same as"; } else { $differ++ }
    Write-Log ("wrote   windows\{0}.json  {1} bytes  sha256 {2}  {3} the shared golden  {4} s" -f $n, (Get-Item -LiteralPath $dest).Length, $sha, $same, $secs)
}

Remove-Item -LiteralPath $Scratch -Recurse -Force -ErrorAction SilentlyContinue
Write-Log ("done: {0} written ({1} differ from the shared goldens), {2} failed" -f ($Families.Count - $failed), $differ, $failed)
exit $failed
