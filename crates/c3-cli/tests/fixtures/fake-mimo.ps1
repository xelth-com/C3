# FAKE mimo (Xiaomi MiMo Code CLI 0.1.18, `mimo run --format json`) for the c3 mimo_engine tests.
# The event shapes follow the scrubbed live samples (crates/c3/src/engines/fixtures/mimo_*).
# Sessions are kept under $env:MIMOCODE_HOME\fake-mimo\ (without MIMOCODE_HOME: the default data
# directory's fake-mimo\, as the real CLI) so `export` and `session list` work.
# The sign-in is "visible" when the data directory holds auth.json (<MIMOCODE_HOME>\data, else
# $XDG_DATA_HOME\mimocode, else <HOME|USERPROFILE>\.local\share\mimocode - the CLI's own resolution):
# `models` lists the Token Plan provider then, and a login turn (no `{env:` in the config) without it
# answers 401 "Invalid API Key" (exit 0), as measured. Every log line carries `auth_visible`.
# Controlled via FAKE_MIMO_* env vars (they reach the child through CODEX_CONSULT_TEST_CHILD_ENV_PASS):
#   FAKE_MIMO_ARGV_LOG=<path>      one JSON line per invocation (argv, env NAMES, MIMOCODE_* values)
#   FAKE_MIMO_REPLY=<file>         the answer text (default OK)
#   FAKE_MIMO_TOOLCALL=<n>         completed read calls on a new turn (each emitted twice, as mimo does)
#   FAKE_MIMO_RESUME_TOOLCALL=<n>  the same on a resumed turn
#   FAKE_MIMO_ERROR=<auth|model|quota|unreachable>  an `error` event, exit 0 (as measured)
#   FAKE_MIMO_EMPTY_STDOUT=<new|resume|all>         no stdout (the session is still recorded)
#   FAKE_MIMO_DENIED_WRITE=1       a write call the permission denies, then the answer
#   FAKE_MIMO_WRITE=<rel>          a rogue write into the working directory
#   FAKE_MIMO_HANG=1               a new turn emits step_start + text, then hangs
#   FAKE_MIMO_DELAY_MS=<n>         sleep before answering (overlap test)
#   FAKE_MIMO_PROVIDERS_OUT=<file> `providers list` prints this (default: 0 credentials)
#   FAKE_MIMO_MODELS_OUT=<file>    the signed-in lines `models` adds (default: xiaomi-token-plan-ams/*)
$ErrorActionPreference = 'Stop'
$u8 = New-Object System.Text.UTF8Encoding($false)
$raw = [string]$env:FAKE_MIMO_ARGS
function Out-Bytes { param([string]$Text) $b = $u8.GetBytes($Text); $s = [Console]::OpenStandardOutput(); $s.Write($b, 0, $b.Length); $s.Flush() }
function Err-Bytes { param([string]$Text) $b = $u8.GetBytes($Text + "`n"); $s = [Console]::OpenStandardError(); $s.Write($b, 0, $b.Length); $s.Flush() }
function J { param($Obj) return (ConvertTo-Json -InputObject $Obj -Compress -Depth 30) }
function Now-Ms { return [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }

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
elseif ($argv -ccontains 'run') { $kind = 'turn' }
elseif ($argv -ccontains 'export') { $kind = 'export' }
elseif (($argv -ccontains 'session') -and ($argv -ccontains 'list')) { $kind = 'sessions' }
elseif ($argv -ccontains 'providers') { $kind = 'providers' }
elseif ($argv -ccontains 'models') { $kind = 'models' }

$model = Get-Flag '-m'
$variant = Get-Flag '--variant'
$session = Get-Flag '-s'
$title = Get-Flag '--title'
function Read-Stdin { $s = [Console]::OpenStandardInput(); $ms = New-Object System.IO.MemoryStream; $s.CopyTo($ms); return $u8.GetString($ms.ToArray()) }
$stdinText = if ($kind -eq 'turn') { Read-Stdin } else { '' }
$cfgText = [string]$env:MIMOCODE_CONFIG_CONTENT
$keyName = ''
if ($cfgText -match '\{env:([A-Za-z0-9_]+)\}') { $keyName = $Matches[1] }
$keySet = $false
if ($keyName) { $keySet = -not [string]::IsNullOrWhiteSpace([Environment]::GetEnvironmentVariable($keyName)) }

$dataDir = $null
if ($env:MIMOCODE_HOME) { $dataDir = Join-Path $env:MIMOCODE_HOME 'data' }
elseif ($env:XDG_DATA_HOME) { $dataDir = Join-Path $env:XDG_DATA_HOME 'mimocode' }
elseif ($env:HOME) { $dataDir = Join-Path $env:HOME '.local\share\mimocode' }
elseif ($env:USERPROFILE) { $dataDir = Join-Path $env:USERPROFILE '.local\share\mimocode' }
$authVisible = [bool]($dataDir -and (Test-Path -LiteralPath (Join-Path $dataDir 'auth.json') -PathType Leaf))

$startMs = Now-Ms
function Write-Log {
    param([long]$EndMs)
    if (-not $env:FAKE_MIMO_ARGV_LOG) { return }
    $names = @(Get-ChildItem Env: | ForEach-Object { $_.Name } | Sort-Object)
    $settings = [ordered]@{}
    foreach ($n in $names) { if ($n -like 'MIMOCODE_*' -or $n -eq 'C3_CHILD' -or $n -eq 'C3_CHILD_ROLE' -or $n -eq 'HOME' -or $n -eq 'ProgramData') { $settings[$n] = [Environment]::GetEnvironmentVariable($n) } }
    $rec = [ordered]@{
        kind = $kind; argv = $argv; cwd = (Get-Location).Path
        model = $model; variant = $variant; session = $session; title = $title
        stdin_len = $stdinText.Length
        git_file = Test-Path -LiteralPath (Join-Path (Get-Location).Path '.git') -PathType Leaf
        key_name = $keyName; key_set = $keySet; auth_visible = $authVisible
        env = $names; settings = $settings
        start_ms = $startMs; end_ms = $EndMs
    }
    [IO.File]::AppendAllText($env:FAKE_MIMO_ARGV_LOG, (J $rec) + "`n", $u8)
}

if ($kind -eq 'version') { Write-Log (Now-Ms); Out-Bytes "0.1.18`n"; exit 0 }

if ($kind -eq 'providers') {
    Write-Log (Now-Ms)
    if ($env:FAKE_MIMO_PROVIDERS_OUT -and (Test-Path -LiteralPath $env:FAKE_MIMO_PROVIDERS_OUT)) {
        Out-Bytes ([IO.File]::ReadAllText($env:FAKE_MIMO_PROVIDERS_OUT, $u8))
    } else {
        Out-Bytes ("Credentials`n  0 credentials`n")
    }
    exit 0
}

if ($kind -eq 'models') {
    Write-Log (Now-Ms)
    $w = " $([char]0x2014) window 1.05M, compacts at 944K"
    $body = "xiaomi/mimo-v2.6-flash$w`nxiaomi/mimo-v2.6-pro$w`nxiaomi/mimo-v2.6-pro-ultraspeed$w`n"
    if ($authVisible) {
        if ($env:FAKE_MIMO_MODELS_OUT -and (Test-Path -LiteralPath $env:FAKE_MIMO_MODELS_OUT)) { $body += [IO.File]::ReadAllText($env:FAKE_MIMO_MODELS_OUT, $u8) }
        else { $body += "xiaomi-token-plan-ams/mimo-v2.6-flash$w`nxiaomi-token-plan-ams/mimo-v2.6-pro$w`n" }
    }
    Out-Bytes $body
    exit 0
}

$store = $null
if ($env:MIMOCODE_HOME) { $store = Join-Path $env:MIMOCODE_HOME 'fake-mimo' }
elseif ($dataDir) { $store = Join-Path $dataDir 'fake-mimo' }
if (-not $store) { Err-Bytes 'fake-mimo: no data directory (MIMOCODE_HOME / HOME)'; exit 2 }
[void](New-Item -ItemType Directory -Force -Path $store)

if ($kind -eq 'sessions') {
    $rows = @()
    foreach ($m in @(Get-ChildItem -LiteralPath $store -Filter '*.meta.json')) { $rows += [IO.File]::ReadAllText($m.FullName, $u8) }
    Write-Log (Now-Ms)
    Out-Bytes ('[' + ($rows -join ',') + ']' + "`n")
    exit 0
}
if ($kind -eq 'export') {
    $sid = $argv[$argv.Count - 1]
    $meta = Join-Path $store "$sid.meta.json"
    Write-Log (Now-Ms)
    if (-not (Test-Path -LiteralPath $meta)) { Err-Bytes "NotFoundError: NotFoundError`n  data: {`n  message: `"Session not found: $sid`",`n},"; exit 1 }
    $info = [IO.File]::ReadAllText($meta, $u8)
    $msgs = @(Get-Content -LiteralPath (Join-Path $store "$sid.messages.jsonl") -Encoding UTF8 | Where-Object { $_.Trim() })
    Out-Bytes ('{"info":' + $info + ',"messages":[' + ($msgs -join ',') + '],"queue":[]}' + "`n")
    exit 0
}
if ($kind -ne 'turn') { Write-Log (Now-Ms); Err-Bytes 'fake-mimo: unknown command'; exit 1 }

# ---- a turn
$cwd = (Get-Location).Path
if ($session) {
    $meta = Join-Path $store "$session.meta.json"
    if (-not (Test-Path -LiteralPath $meta)) {
        Write-Log (Now-Ms)
        Err-Bytes "NotFoundError: NotFoundError`n   hostCode: undefined,`n       data: {`n  message: `"Session not found: $session`",`n},"
        exit 1
    }
    $m = [IO.File]::ReadAllText($meta, $u8) | ConvertFrom-Json
    if ($m.directory -ne $cwd) {
        Write-Log (Now-Ms)
        Err-Bytes "OwnershipError: Session execution is not owned by the current instance: $session"
        exit 1
    }
    $sid = $session
} else {
    $n = @(Get-ChildItem -LiteralPath $store -Filter '*.meta.json').Count + 1
    $sid = 'ses_c3fake' + $n.ToString('00000000000000000000')
    $meta = [ordered]@{ id = $sid; title = $title; updated = $startMs; created = $startMs; projectId = 'global'; directory = $cwd }
    [IO.File]::WriteAllText((Join-Path $store "$sid.meta.json"), (J $meta), $u8)
}
$msgFile = Join-Path $store "$sid.messages.jsonl"
function Add-Msg { param($Obj) [IO.File]::AppendAllText($msgFile, (J $Obj) + "`n", $u8) }
# the user message carries the prompt as the CLI stores it (measured: stdin, a line break around it)
Add-Msg ([ordered]@{ info = [ordered]@{ role = 'user'; id = "msg_u$startMs"; time = @{ created = $startMs } }; parts = @([ordered]@{ type = 'text'; text = "`n$stdinText`n" }, [ordered]@{ type = 'text'; synthetic = $true; text = '<system-reminder>env</system-reminder>' }) })

if ($env:FAKE_MIMO_DELAY_MS) { Start-Sleep -Milliseconds ([int]$env:FAKE_MIMO_DELAY_MS) }
if ($env:FAKE_MIMO_WRITE) { [IO.File]::WriteAllText((Join-Path $cwd $env:FAKE_MIMO_WRITE), "rogue write`n", $u8) }
Err-Bytes ("WARN  2026-12-08T12:00:00 +1ms service=provider providerID=c3-mimo modelID=" + ($model -replace '^c3-mimo/', '') + " defaulting_to=1000000 limit.context not configured and not found in models.dev")

$lines = New-Object System.Collections.Generic.List[string]
function Ev { param([string]$Type, $Part) $o = [ordered]@{ type = $Type; timestamp = (Now-Ms); sessionID = $sid; part = $Part }; $lines.Add((J $o)) }
$empty = ($env:FAKE_MIMO_EMPTY_STDOUT -eq 'all') -or ($env:FAKE_MIMO_EMPTY_STDOUT -eq 'new' -and -not $session) -or ($env:FAKE_MIMO_EMPTY_STDOUT -eq 'resume' -and $session)
# a login turn (the CLI's own provider, no key reference) without a visible sign-in: 401
$errKind = [string]$env:FAKE_MIMO_ERROR
if (-not $errKind -and -not $keyName -and -not $authVisible) { $errKind = 'nosignin' }

if ($errKind) {
    $err = switch ($errKind) {
        'nosignin' { [ordered]@{ name = 'APIError'; data = [ordered]@{ message = 'Invalid API Key: Please provide valid API Key'; statusCode = 401; isRetryable = $false } } }
        'auth' { [ordered]@{ name = 'APIError'; data = [ordered]@{ message = 'Invalid API Key'; statusCode = 401; isRetryable = $false; responseHeaders = @{ server = 'MiFE/3.4.29'; 'x-model-request-id' = 'req-test' } } } }
        'quota' { [ordered]@{ name = 'APIError'; data = [ordered]@{ message = 'Too Many Requests'; statusCode = 429; isRetryable = $true; responseHeaders = @{ server = 'MiFE/3.4.29' } } } }
        'model' { [ordered]@{ name = 'UnknownError'; data = [ordered]@{ message = "Model not found: $model." } } }
        default { [ordered]@{ name = 'UnknownError'; data = [ordered]@{ message = 'Unable to connect. Is the computer able to access the url?' } } }
    }
    if ($errKind -eq 'model') { Err-Bytes "ProviderModelNotFoundError: ProviderModelNotFoundError`n       data: {`n  providerID: `"c3-mimo`",`n  modelID: `"$($model -replace '^c3-mimo/', '')`",`n  suggestions: [],`n}," }
    Add-Msg ([ordered]@{ info = [ordered]@{ role = 'assistant'; id = "msg_a$startMs"; time = @{ created = (Now-Ms); completed = (Now-Ms) }; error = $err; tokens = @{ input = 0; output = 0; reasoning = 0; cache = @{ read = 0; write = 0 } } }; parts = @() })
    $o = [ordered]@{ type = 'error'; timestamp = (Now-Ms); sessionID = $sid; error = $err }
    if (-not $empty) { Out-Bytes ((J $o) + "`n") }
    Write-Log (Now-Ms)
    exit 0
}

$replyText = if ($env:FAKE_MIMO_REPLY -and (Test-Path -LiteralPath $env:FAKE_MIMO_REPLY)) { [IO.File]::ReadAllText($env:FAKE_MIMO_REPLY, $u8) } else { 'OK' }
$tc = 0
if ($session) { if ($env:FAKE_MIMO_RESUME_TOOLCALL) { $tc = [int]$env:FAKE_MIMO_RESUME_TOOLCALL } }
elseif ($env:FAKE_MIMO_TOOLCALL) { $tc = [int]$env:FAKE_MIMO_TOOLCALL }

$tok1 = [ordered]@{ total = 1015; input = 1000; output = 10; reasoning = 5; cache = [ordered]@{ write = 0; read = 0 } }
$tok2 = [ordered]@{ total = 2040; input = 1200; output = 30; reasoning = 10; cache = [ordered]@{ write = 0; read = 800 } }
$aParts = New-Object System.Collections.Generic.List[object]
Ev 'step_start' ([ordered]@{ type = 'step-start' })
if ($env:FAKE_MIMO_HANG -eq '1' -and -not $session) {
    Ev 'text' ([ordered]@{ type = 'text'; text = 'partial review text' })
    Out-Bytes (($lines -join "`n") + "`n")
    Start-Sleep -Seconds 600
    exit 0
}
if ($env:FAKE_MIMO_DENIED_WRITE -eq '1') {
    $p = [ordered]@{ type = 'tool'; execution = 'started'; callID = 'call_w1'; tool = 'write'; state = [ordered]@{ status = 'error'; error = 'The user has specified a rule which prevents you from using this specific tool call.' } }
    Ev 'tool_use' $p; Ev 'tool_use' $p
    $aParts.Add($p)
}
for ($i = 1; $i -le $tc; $i++) {
    $p = [ordered]@{ type = 'tool'; execution = 'started'; callID = "call_r$i"; tool = 'read'; state = [ordered]@{ status = 'completed'; input = @{ file_path = 'app.txt' }; output = '1: one' } }
    Ev 'tool_use' $p; Ev 'tool_use' $p
    $aParts.Add($p)
}
$total = 2040
if ($tc -gt 0) {
    Ev 'step_finish' ([ordered]@{ type = 'step-finish'; reason = 'tool-calls'; tokens = $tok1 })
    Ev 'tool_use' $aParts[$aParts.Count - 1]
    Ev 'step_start' ([ordered]@{ type = 'step-start' })
    $total = 3055
}
Ev 'text' ([ordered]@{ type = 'text'; text = $replyText })
Ev 'step_finish' ([ordered]@{ type = 'step-finish'; reason = 'stop'; tokens = $tok2 })
$aParts.Add([ordered]@{ type = 'text'; text = $replyText })
Add-Msg ([ordered]@{ info = [ordered]@{ role = 'assistant'; id = "msg_a$startMs"; finish = 'stop'; time = @{ created = (Now-Ms); completed = (Now-Ms) }; tokens = $tok2 }; parts = $aParts.ToArray() })

if (-not $empty) { Out-Bytes (($lines -join "`n") + "`n") }
Write-Log (Now-Ms)
exit 0
