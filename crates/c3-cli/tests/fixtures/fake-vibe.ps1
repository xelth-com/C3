# FAKE vibe (Mistral Vibe CLI headless) for the c3 vibe_engine test suite.
# Controlled via FAKE_VIBE_* env vars:
#   FAKE_VIBE_ARGV_LOG=<path>
#   FAKE_VIBE_REPLY=<file>
#   FAKE_VIBE_RESUME_REPLY=<file>
#   FAKE_VIBE_TOOLCALL=1
#   FAKE_VIBE_RESUME_TOOLCALL=<n>
#   FAKE_VIBE_SESSION=<uuid|other|bad>
#   FAKE_VIBE_ERROR=<text>
#   FAKE_VIBE_EXIT=<n>
#   FAKE_VIBE_WRITE=<rel>   (writes to cwd to test throwaway worktree drift failure)
#   FAKE_VIBE_DENIED=1      (a write the approval policy denied: an effect that read nothing)
#   FAKE_VIBE_DISCARDED=1   (a discarded assistant draft before the committed answer)
#   FAKE_VIBE_LATE=1        (a late status update of call_1 after the answer)
# The log records the variable NAMES of the child's environment, and the VALUES of the Vibe
# settings the bridge forces (VIBE_ENABLE_*, VIBE_OUTSIDE_WORKDIR, VIBE_BYPASS_TOOL_PERMISSIONS,
# VIBE_ENABLED_TOOLS) and of C3_CHILD - none of them a secret.
$ErrorActionPreference = 'Stop'
$u8 = New-Object System.Text.UTF8Encoding($false)
$raw = [string]$env:FAKE_VIBE_ARGS
function Out-Bytes { param([string]$Text) $b = $u8.GetBytes($Text); $s = [Console]::OpenStandardOutput(); $s.Write($b, 0, $b.Length); $s.Flush() }
function Err-Bytes { param([string]$Text) $b = $u8.GetBytes($Text + "`r`n"); $s = [Console]::OpenStandardError(); $s.Write($b, 0, $b.Length); $s.Flush() }
function J { param($Obj) return (ConvertTo-Json -InputObject $Obj -Compress -Depth 30) }

function Split-CrtArgs {
    param([string]$Line)
    $out = New-Object System.Collections.Generic.List[string]
    $cur = New-Object System.Text.StringBuilder
    $inQ = $false; $have = $false; $i = 0
    while ($i -lt $Line.Length) {
        $c = $Line[$i]
        if ($c -eq [char]'\') {
            $n = 0
            while ($i -lt $Line.Length -and $Line[$i] -eq [char]'\') { $n++; $i++ }
            if ($i -lt $Line.Length -and $Line[$i] -eq [char]'"') {
                [void]$cur.Append('\', [int][Math]::Floor($n / 2))
                if ($n % 2 -eq 1) { [void]$cur.Append('"'); $i++ } else { $inQ = -not $inQ; $i++ }
            } else { [void]$cur.Append('\', $n) }
            $have = $true
            continue
        }
        if ($c -eq [char]'"') {
            if ($inQ -and $i + 1 -lt $Line.Length -and $Line[$i + 1] -eq [char]'"') { [void]$cur.Append('"'); $i += 2; $have = $true; continue }
            $inQ = -not $inQ; $i++; $have = $true; continue
        }
        if (-not $inQ -and ($c -eq [char]' ' -or $c -eq [char]"`t")) {
            if ($have) { $out.Add($cur.ToString()); [void]$cur.Clear(); $have = $false }
            $i++; continue
        }
        [void]$cur.Append($c); $have = $true; $i++
    }
    if ($have) { $out.Add($cur.ToString()) }
    return , ([string[]]$out.ToArray())
}

$argv = Split-CrtArgs $raw
function Get-Flag { param([string]$Name) for ($k = 0; $k -lt $argv.Count - 1; $k++) { if ($argv[$k] -ceq $Name) { return $argv[$k + 1] } }; return '' }

$kind = 'other'
if (($argv -ccontains '--version') -or ($argv -ccontains '-v')) { $kind = 'version' }
elseif ($argv -ccontains '--prompt-file') { $kind = 'turn' }

$promptFile = Get-Flag '--prompt-file'
$outDir = Get-Flag '--output-dir'
$model = Get-Flag '--model'
$thinking = Get-Flag '--thinking'
$resume = Get-Flag '--resume'

if ($env:FAKE_VIBE_ARGV_LOG) {
    $envNames = @(Get-ChildItem Env: | ForEach-Object { $_.Name } | Sort-Object)
    $settings = [ordered]@{}
    Get-ChildItem Env: | Where-Object { $_.Name -match '^(VIBE_ENABLE_|VIBE_ENABLED_TOOLS$|VIBE_OUTSIDE_WORKDIR$|VIBE_BYPASS_TOOL_PERMISSIONS$|C3_CHILD$)' } | Sort-Object Name | ForEach-Object { $settings[$_.Name] = $_.Value }
    $rec = [ordered]@{
        kind = $kind
        argv = $argv
        cwd = (Get-Location).Path
        prompt_file = $promptFile
        prompt_exists = ($promptFile -ne '') -and (Test-Path -LiteralPath $promptFile -PathType Leaf)
        out_dir = $outDir
        model = $model
        thinking = $thinking
        resume = $resume
        git_file = Test-Path -LiteralPath (Join-Path (Get-Location).Path '.git') -PathType Leaf
        env = $envNames
        settings = $settings
    }
    [IO.File]::AppendAllText($env:FAKE_VIBE_ARGV_LOG, (J $rec) + "`n", $u8)
}

if ($kind -eq 'version') {
    Out-Bytes "vibe 3.2.1`n"
    exit 0
}

if ($env:FAKE_VIBE_ERROR) {
    Err-Bytes "Reading API keys from the system keyring (set them as environment variables to skip this)"
    Err-Bytes ("error: " + $env:FAKE_VIBE_ERROR)
    exit 1
}

if ($env:FAKE_VIBE_WRITE) {
    $wp = Join-Path (Get-Location).Path $env:FAKE_VIBE_WRITE
    [IO.File]::WriteAllText($wp, "rogue write`n", $u8)
}

$sid = if ($resume) { $resume } else { 'a3f84518-286a-6622-fa12-fbb16cafc223' }
if ($env:FAKE_VIBE_SESSION -eq 'other') { $sid = '11111111-2222-3333-4444-555555555555' }
elseif ($env:FAKE_VIBE_SESSION -eq 'bad') { $sid = 'not-a-uuid' }

$replyPath = if ($resume -and $env:FAKE_VIBE_RESUME_REPLY) { $env:FAKE_VIBE_RESUME_REPLY } else { $env:FAKE_VIBE_REPLY }
$replyText = if ($replyPath -and (Test-Path -LiteralPath $replyPath)) { [IO.File]::ReadAllText($replyPath, $u8) } else { 'OK' }

$tc = 0
if ($resume) {
    if ($env:FAKE_VIBE_RESUME_TOOLCALL) { $tc = [int]$env:FAKE_VIBE_RESUME_TOOLCALL }
} else {
    if ($env:FAKE_VIBE_TOOLCALL -eq '1') { $tc = 1 }
}

$lines = New-Object System.Collections.Generic.List[string]
for ($i = 1; $i -le $tc; $i++) {
    $lines.Add((J ([ordered]@{
        id = "effect-$i"
        sessionId = $sid
        type = 'effect'
        toolCallId = "call_$i"
        detail = @{ toolName = 'file_system.read_file' }
        state = @{ status = 'completed' }
    })))
}
if ($env:FAKE_VIBE_DENIED -eq '1') {
    $lines.Add((J ([ordered]@{
        id = 'effect-denied'
        sessionId = $sid
        generationStatus = 'completed'
        type = 'effect'
        title = 'file_system.write_file'
        toolCallId = 'call_denied'
        detail = [ordered]@{ toolName = 'file_system.write_file'; kind = 'file_write' }
        state = [ordered]@{ status = 'failed'; decision = 'skip'; error = @{ code = 'tool_denied'; message = 'Tool execution denied by approval policy' } }
    })))
}
if ($env:FAKE_VIBE_DISCARDED -eq '1') {
    $lines.Add((J ([ordered]@{
        id = 'assistant-0'
        sessionId = $sid
        generationStatus = 'completed'
        type = 'message'
        role = 'assistant'
        content = @(@{ type = 'text'; text = 'DISCARDED DRAFT' })
        outcome = [ordered]@{ type = 'discarded'; cause = 'retry' }
    })))
}
$lines.Add((J ([ordered]@{
    id = 'assistant-1'
    sessionId = $sid
    generationStatus = 'completed'
    type = 'message'
    role = 'assistant'
    content = @(@{ type = 'text'; text = $replyText })
    outcome = @{ type = 'committed' }
})))
if ($env:FAKE_VIBE_LATE -eq '1' -and $tc -ge 1) {
    $lines.Add((J ([ordered]@{
        id = 'effect-1'
        sessionId = $sid
        type = 'effect'
        toolCallId = 'call_1'
        detail = @{ toolName = 'file_system.read_file' }
        state = @{ status = 'completed' }
    })))
}

if ($outDir) {
    New-Item -ItemType Directory -Force $outDir | Out-Null
    $exportObj = [ordered]@{
        outcome = 'finished'
        stop_reason = $null
        error = $null
        session_id = $sid
        usage = [ordered]@{
            input_tokens = 1200
            output_tokens = 85
            cached_input_tokens = 400
            total_tokens = 1285
        }
        cost_usd = 0.0
    }
    [IO.File]::WriteAllText((Join-Path $outDir 'export.json'), (J $exportObj), $u8)
}

Err-Bytes "Reading API keys from the system keyring (set them as environment variables to skip this)"
Out-Bytes (($lines -join "`n") + "`n")

if ($env:FAKE_VIBE_EXIT) { exit ([int]$env:FAKE_VIBE_EXIT) }
exit 0
