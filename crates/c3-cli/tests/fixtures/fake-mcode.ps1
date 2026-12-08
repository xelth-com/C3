# FAKE mcode (MiniMax Code CLI headless) for the c3 mcode_engine test suite.
# Controlled via FAKE_MCODE_* env vars:
#   FAKE_MCODE_ARGV_LOG=<path>
#   FAKE_MCODE_REPLY=<file>
#   FAKE_MCODE_RESUME_REPLY=<file>
#   FAKE_MCODE_TOOLCALL=1
#   FAKE_MCODE_RESUME_TOOLCALL=<n>
#   FAKE_MCODE_SESSION=<id|other|bad>
#   FAKE_MCODE_ERROR=<text>
#   FAKE_MCODE_EXIT=<n>
#   FAKE_MCODE_WRITE=<rel>
$ErrorActionPreference = 'Stop'
$u8 = New-Object System.Text.UTF8Encoding($false)
$raw = [string]$env:FAKE_MCODE_ARGS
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
elseif ($argv -ccontains 'exec') { $kind = 'turn' }

$cfgPath = Get-Flag '--config'
$model = Get-Flag '--model'
$effort = Get-Flag '--effort'
$session = Get-Flag '--session'
$cwdArg = Get-Flag '--cwd'
$cfgText = if ($cfgPath -and (Test-Path -LiteralPath $cfgPath)) { [IO.File]::ReadAllText($cfgPath, $u8) } else { '' }
$stdinText = if ($kind -eq 'turn') { [Console]::In.ReadToEnd() } else { '' }

if ($env:FAKE_MCODE_ARGV_LOG) {
    $envNames = @(Get-ChildItem Env: | ForEach-Object { $_.Name } | Sort-Object)
    $rec = [ordered]@{
        kind = $kind
        argv = $argv
        cwd = (Get-Location).Path
        cwd_arg = $cwdArg
        config_path = $cfgPath
        config_text = $cfgText
        model = $model
        effort = $effort
        session = $session
        stdin_len = $stdinText.Length
        git_file = Test-Path -LiteralPath (Join-Path (Get-Location).Path '.git') -PathType Leaf
        env = $envNames
    }
    [IO.File]::AppendAllText($env:FAKE_MCODE_ARGV_LOG, (J $rec) + "`n", $u8)
}

if ($kind -eq 'version') {
    Out-Bytes "0.8.5`n"
    exit 0
}

$sid = if ($session) { $session } else { 'mvs_a2368115557c42b1a38d18fe3d06acdf' }
if ($env:FAKE_MCODE_SESSION -eq 'other') { $sid = 'mvs_11112222333344445555666677778888' }
elseif ($env:FAKE_MCODE_SESSION -eq 'bad') { $sid = '' }

if ($env:FAKE_MCODE_ERROR) {
    Err-Bytes ("mcode exec failed: " + $env:FAKE_MCODE_ERROR)
    $code = if ($env:FAKE_MCODE_EXIT) { [int]$env:FAKE_MCODE_EXIT } else { 4 }
    exit $code
}

if ($env:FAKE_MCODE_WRITE) {
    $wp = Join-Path (Get-Location).Path $env:FAKE_MCODE_WRITE
    [IO.File]::WriteAllText($wp, "rogue write`n", $u8)
}

$replyPath = if ($session -and $env:FAKE_MCODE_RESUME_REPLY) { $env:FAKE_MCODE_RESUME_REPLY } else { $env:FAKE_MCODE_REPLY }
$replyText = if ($replyPath -and (Test-Path -LiteralPath $replyPath)) { [IO.File]::ReadAllText($replyPath, $u8) } else { 'OK' }

$tc = 0
if ($session) {
    if ($env:FAKE_MCODE_RESUME_TOOLCALL) { $tc = [int]$env:FAKE_MCODE_RESUME_TOOLCALL }
} else {
    if ($env:FAKE_MCODE_TOOLCALL -eq '1') { $tc = 1 }
}

$lines = New-Object System.Collections.Generic.List[string]
$lines.Add((J ([ordered]@{ schemaVersion = 1; sequence = 1; runId = 'exec_turn_1'; sessionId = $sid; turnId = 'turn_1'; type = 'exec.started' })))
$lines.Add((J ([ordered]@{ schemaVersion = 1; sequence = 2; runId = 'exec_turn_1'; sessionId = $sid; turnId = 'turn_1'; type = 'session.started' })))
$lines.Add((J ([ordered]@{ schemaVersion = 1; sequence = 3; runId = 'exec_turn_1'; sessionId = $sid; turnId = 'turn_1'; type = 'turn.started' })))
for ($i = 1; $i -le $tc; $i++) {
    $lines.Add((J ([ordered]@{
        schemaVersion = 1; sequence = 3 + $i; runId = 'exec_turn_1'; sessionId = $sid; turnId = 'turn_1'
        type = 'item.started'
        item = @{ id = "call_$i"; type = 'tool_call'; toolCall = @{ id = "call_$i"; name = 'read'; status = 1 } }
    })))
    $lines.Add((J ([ordered]@{
        schemaVersion = 1; sequence = 10 + $i; runId = 'exec_turn_1'; sessionId = $sid; turnId = 'turn_1'
        type = 'item.completed'
        item = @{ id = "call_$i"; type = 'tool_call'; toolCall = @{ id = "call_$i"; name = 'read'; status = 2 } }
    })))
}
$lines.Add((J ([ordered]@{
    schemaVersion = 1; sequence = 30; runId = 'exec_turn_1'; sessionId = $sid; turnId = 'turn_1'
    type = 'item.completed'
    item = @{ id = 'msg-1'; type = 'agent_message'; content = $replyText }
})))
$usage = [ordered]@{ inputTokens = 1400; outputTokens = 72; cacheReadTokens = 600; totalTokens = 1472 }
$lines.Add((J ([ordered]@{
    schemaVersion = 1; sequence = 31; runId = 'exec_turn_1'; sessionId = $sid; turnId = 'turn_1'
    type = 'turn.completed'
    usage = $usage
    durationMs = 1200
})))
$lines.Add((J ([ordered]@{
    schemaVersion = 1; sequence = 32; runId = 'exec_turn_1'; sessionId = $sid; turnId = 'turn_1'
    type = 'exec.completed'
    result = @{
        schemaVersion = 1; type = 'exec.result'; runId = 'exec_turn_1'; sessionId = $sid; turnId = 'turn_1'
        status = 'succeeded'; output = $replyText; usage = $usage; durationMs = 1200
    }
})))

Out-Bytes (($lines -join "`n") + "`n")
if ($env:FAKE_MCODE_EXIT) { exit ([int]$env:FAKE_MCODE_EXIT) }
exit 0
