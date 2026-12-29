# FAKE qwen (Alibaba Qwen Code CLI 0.31.0, `qwen -o stream-json ...`, the prompt on stdin) for the
# c3 qwen_engine tests. The event shapes follow the scrubbed measured samples
# (crates/c3/src/engines/fixtures/qwen_*).
# The tool set a turn offers is the CLI's full set minus `--exclude-tools`; the permission mode is
# `--approval-mode`; the model is `-m` when a provider entry defines it (C3's settings layer at
# QWEN_CODE_SYSTEM_SETTINGS_PATH, else the lowest layer at QWEN_CODE_SYSTEM_DEFAULTS_PATH under its
# selected auth type), else - as measured - the first entry's id (the silent fallback). The key is
# the entry's `envKey`, looked up in the environment, else in the layer's `env` (fabricated test
# files only). Sessions live under $env:QWEN_HOME\fake-qwen\ with their working directory.
# Controlled via FAKE_QWEN_* env vars (they reach the child through CODEX_CONSULT_TEST_CHILD_ENV_PASS):
#   FAKE_QWEN_ARGV_LOG=<path>      one JSON line per invocation (argv, env NAMES, the values of
#                                  QWEN_*, HOME, USERPROFILE, C3_CHILD*, C3's settings layer, the home's entries)
#   FAKE_QWEN_REPLY=<file>         the answer text (default OK)
#   FAKE_QWEN_TOOLCALL=<n>         completed read_file calls on a new turn
#   FAKE_QWEN_RESUME_TOOLCALL=<n>  the same on a resumed turn
#   FAKE_QWEN_ERROR=<auth|balance|quota|plan|server|connection|echo-key>  an API error result, exit 1
#                                  (as measured; `plan` = the live Token Plan "Quota exhausted" text;
#                                  `echo-key` = a 401 whose text, and a stderr line, echo the value of
#                                  the entry's key variable - NOT measured, a hostile/buggy CLI)
#   FAKE_QWEN_VERSION=<v>          what `--version` prints (default 0.31.0)
#   FAKE_QWEN_SECOND_INIT=1        after the answer text, a second init event offering run_shell_command
#   FAKE_QWEN_EXTRA_TOOL=<name>    the init event offers this tool too
#   FAKE_QWEN_RESUME_EXTRA_TOOL=<name>  the same, on a resumed turn only
#   FAKE_QWEN_MCP=1                the init event lists one connected MCP server
#   FAKE_QWEN_INIT_MODEL=<id>      the init event names this model
#   FAKE_QWEN_NO_INIT=1            the stream starts with an assistant message (no init event)
#   FAKE_QWEN_OTHER_SESSION=1      the stream names another session than the one asked for
#   FAKE_QWEN_DENIED_WRITE=1       a write_file call the permission declines, then the answer
#   FAKE_QWEN_WRITE=<rel>          a rogue write into the working directory
#   FAKE_QWEN_HANG=1               a new turn emits init + text, then hangs
#   FAKE_QWEN_NO_INPUT=<n>         the first <n> turns miss the prompt on stdin (as measured), exit 1
#   FAKE_QWEN_SPLIT_KEY=1          the answer holds the value of the entry's key variable, split over
#                                  two text parts; the result event carries no answer
#   FAKE_QWEN_ESCAPE_KEY=1         that value is written with JSON escapes wherever the stream has it
#   FAKE_QWEN_EARLY_RESULT=1       a successful result with the answer comes before the init event
#   FAKE_QWEN_INIT_NO_SESSION=1    the init event names no session (the other events do)
#   FAKE_QWEN_RESUME_LOCK_DIR=<p>  a resumed turn makes that folder read-only
#   FAKE_QWEN_RESUME_MOVE_DIR=<p>  a resumed turn renames that folder to <p>-moved
#   FAKE_QWEN_RESUME_HANG=1        a resumed turn emits init + text, then hangs
#   FAKE_QWEN_RESUME_SPLIT_TOOLS=<lf|cr>  a resumed turn emits init + two tool calls whose results
#                                  hold the value of the entry's key variable, split over them, and
#                                  ends without an answer; `cr`: its lines end with a lone CR
#   FAKE_QWEN_ECHO_HANG=1          a new turn emits init + a text with the value of the entry's key
#                                  variable (on stderr too), then hangs
#   FAKE_QWEN_MKDIR=<path>         make a directory there (C3 cannot write a file of that name)
#   FAKE_QWEN_VERSION_TOUCH=<path> `--version` appends a byte to that file
#   FAKE_QWEN_RETRY_HANG=1         a new turn emits init + two provider retries, then hangs
#   FAKE_QWEN_DELAY_MS=<n>         sleep before answering (overlap test)
#   FAKE_QWEN_TOUCH_DEFAULTS=1     append a byte to the lowest layer's file (a CLI migration); a write
#                                  that fails (the file held by C3) is reported on stderr and the turn
#                                  goes on
$ErrorActionPreference = 'Stop'
$u8 = New-Object System.Text.UTF8Encoding($false)
$raw = [string]$env:FAKE_QWEN_ARGS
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

$kind = 'turn'
if ($argv -ccontains '--version') { $kind = 'version' }
$model = Get-Flag '-m'
$sessionArg = Get-Flag '--session-id'
$resumeArg = Get-Flag '--resume'
$mode = Get-Flag '--approval-mode'
if (-not $mode) { $mode = 'default' }
$excluded = @((Get-Flag '--exclude-tools') -split ',' | Where-Object { $_ })
function Read-Stdin { $s = [Console]::OpenStandardInput(); $ms = New-Object System.IO.MemoryStream; $s.CopyTo($ms); return $u8.GetString($ms.ToArray()) }
$stdinText = if ($kind -eq 'turn') { Read-Stdin } else { '' }

function Read-Layer { param([string]$Path) if ($Path -and (Test-Path -LiteralPath $Path -PathType Leaf)) { try { return ([IO.File]::ReadAllText($Path, $u8) | ConvertFrom-Json) } catch { return $null } }; return $null }
$sys = Read-Layer $env:QWEN_CODE_SYSTEM_SETTINGS_PATH
$defaultsBefore = $null
if ($env:QWEN_CODE_SYSTEM_DEFAULTS_PATH -and (Test-Path -LiteralPath $env:QWEN_CODE_SYSTEM_DEFAULTS_PATH -PathType Leaf)) { $defaultsBefore = [IO.File]::ReadAllText($env:QWEN_CODE_SYSTEM_DEFAULTS_PATH, $u8) }
$low = Read-Layer $env:QWEN_CODE_SYSTEM_DEFAULTS_PATH

# the provider entries the run sees (the highest layer that names an auth type wins)
$authType = ''; $entries = @(); $layerEnv = $null
foreach ($layer in @($sys, $low)) {
    if (-not $layer) { continue }
    $t = $null
    if ($layer.security -and $layer.security.auth) { $t = $layer.security.auth.selectedType }
    if ($t -and -not $authType) {
        $authType = [string]$t
        if ($layer.modelProviders -and $layer.modelProviders.$authType) { $entries = @($layer.modelProviders.$authType) }
    }
    if (-not $layerEnv -and $layer.env) { $layerEnv = $layer.env }
}
$entry = $entries | Where-Object { $_.id -ceq $model } | Select-Object -First 1
$initModel = $model
if (-not $entry -and $entries.Count -gt 0) { $entry = $entries[0]; $initModel = [string]$entry.id }
if ($env:FAKE_QWEN_INIT_MODEL) { $initModel = $env:FAKE_QWEN_INIT_MODEL }
$keyName = if ($entry) { [string]$entry.envKey } else { '' }
$keySet = $false
if ($keyName) {
    $keySet = -not [string]::IsNullOrWhiteSpace([Environment]::GetEnvironmentVariable($keyName))
    if (-not $keySet -and $layerEnv -and $layerEnv.$keyName) { $keySet = $true }
}

$qhome = [string]$env:QWEN_HOME
$homeEntries = @()
if ($qhome -and (Test-Path -LiteralPath $qhome)) { $homeEntries = @(Get-ChildItem -LiteralPath $qhome -Force | ForEach-Object { $_.Name } | Sort-Object) }
$startMs = Now-Ms
function Write-Log {
    param([long]$EndMs)
    if (-not $env:FAKE_QWEN_ARGV_LOG) { return }
    $names = @(Get-ChildItem Env: | ForEach-Object { $_.Name } | Sort-Object)
    $settings = [ordered]@{}
    foreach ($n in $names) { if ($n -like 'QWEN_*' -or $n -eq 'C3_CHILD' -or $n -eq 'C3_CHILD_ROLE' -or $n -eq 'HOME' -or $n -eq 'USERPROFILE') { $settings[$n] = [Environment]::GetEnvironmentVariable($n) } }
    $trusted = ''
    if ($env:QWEN_CODE_TRUSTED_FOLDERS_PATH -and (Test-Path -LiteralPath $env:QWEN_CODE_TRUSTED_FOLDERS_PATH)) { $trusted = [IO.File]::ReadAllText($env:QWEN_CODE_TRUSTED_FOLDERS_PATH, $u8).Trim() }
    $rec = [ordered]@{
        kind = $kind; argv = $argv; cwd = (Get-Location).Path
        model = $model; init_model = $initModel; session_id = $sessionArg; resume = $resumeArg; mode = $mode
        stdin_len = $stdinText.Length
        git_file = Test-Path -LiteralPath (Join-Path (Get-Location).Path '.git') -PathType Leaf
        key_name = $keyName; key_set = $keySet; auth_type = $authType
        env = $names; settings = $settings; system_settings = $sys; trusted_folders = $trusted
        home_entries = $homeEntries
        start_ms = $startMs; end_ms = $EndMs
    }
    [IO.File]::AppendAllText($env:FAKE_QWEN_ARGV_LOG, (J $rec) + "`n", $u8)
}

if ($kind -eq 'version') { if ($env:FAKE_QWEN_VERSION_TOUCH) { try { [IO.File]::AppendAllText($env:FAKE_QWEN_VERSION_TOUCH, "`n", $u8) } catch { Err-Bytes 'fake-qwen: the file could not be written' } }; Write-Log (Now-Ms); $ver = if ($env:FAKE_QWEN_VERSION) { $env:FAKE_QWEN_VERSION } else { '0.31.0' }; Out-Bytes "$ver`n"; exit 0 }

Err-Bytes ([string][char]0x26A0 + ' Safe mode: --core-tools flag is ignored (settings-sourced core tools are also disabled).')
if (-not $qhome) { Err-Bytes 'fake-qwen: no QWEN_HOME'; exit 2 }
$store = Join-Path $qhome 'fake-qwen'
[void](New-Item -ItemType Directory -Force -Path $store)
$cwd = (Get-Location).Path
if ($env:FAKE_QWEN_NO_INPUT) {
    $missed = Join-Path $qhome 'fake-qwen-missed'
    $times = if (Test-Path -LiteralPath $missed) { [int][IO.File]::ReadAllText($missed, $u8) } else { 0 }
    if ($times -lt [int]$env:FAKE_QWEN_NO_INPUT) {
        [IO.File]::WriteAllText($missed, "$($times + 1)", $u8)
        Err-Bytes 'No input provided via stdin. Input can be provided by piping data into gemini or using the --prompt option.'
        Write-Log (Now-Ms); exit 1
    }
}

if ($resumeArg) {
    $meta = Join-Path $store "$resumeArg.json"
    $ok = $false
    if (Test-Path -LiteralPath $meta) { $m = [IO.File]::ReadAllText($meta, $u8) | ConvertFrom-Json; $ok = ($m.cwd -eq $cwd) }
    if (-not $ok) {
        Write-Log (Now-Ms)
        Err-Bytes "No saved session found with ID $resumeArg. Run ``qwen --resume`` without an ID to choose from existing sessions."
        exit 1
    }
    $sid = $resumeArg
} else {
    $sid = if ($sessionArg) { $sessionArg } else { [guid]::NewGuid().ToString() }
    [IO.File]::WriteAllText((Join-Path $store "$sid.json"), (J ([ordered]@{ id = $sid; cwd = $cwd })), $u8)
}
$shownSid = if ($env:FAKE_QWEN_OTHER_SESSION -eq '1') { [guid]::NewGuid().ToString() } else { $sid }

if ($env:FAKE_QWEN_DELAY_MS) { Start-Sleep -Milliseconds ([int]$env:FAKE_QWEN_DELAY_MS) }
if ($env:FAKE_QWEN_MKDIR) { [void](New-Item -ItemType Directory -Force -Path $env:FAKE_QWEN_MKDIR) }
if ($env:FAKE_QWEN_WRITE) { [IO.File]::WriteAllText((Join-Path $cwd $env:FAKE_QWEN_WRITE), "rogue write`n", $u8) }
if ($env:FAKE_QWEN_TOUCH_DEFAULTS -eq '1' -and $env:QWEN_CODE_SYSTEM_DEFAULTS_PATH) {
    try { [IO.File]::AppendAllText($env:QWEN_CODE_SYSTEM_DEFAULTS_PATH, "`n", $u8) } catch { Err-Bytes 'fake-qwen: the settings file could not be written' }
}

$n = 0
function Uid { $script:n++; return [guid]::NewGuid().ToString() }
$lines = New-Object System.Collections.Generic.List[string]
function Emit { param($Obj) $lines.Add((J $Obj)) }
function Flush-Lines {
    if ($lines.Count -eq 0) { return }
    $out = ($lines -join "`n") + "`n"
    if ($env:FAKE_QWEN_ESCAPE_KEY -eq '1') {
        $kv = [Environment]::GetEnvironmentVariable($keyName)
        $out = $out.Replace($kv, (-join ($kv.ToCharArray() | ForEach-Object { '\u{0:x4}' -f [int]$_ })))
    }
    Out-Bytes $out; $lines.Clear()
}
$zero = [ordered]@{ input_tokens = 0; output_tokens = 0 }

# a missing key: no init event, one error result, exit 1 (measured)
if ($keyName -and -not $keySet) {
    Emit ([ordered]@{ type = 'result'; subtype = 'error_during_execution'; uuid = (Uid); session_id = $shownSid; is_error = $true; duration_ms = 0; duration_api_ms = 0; num_turns = 0; usage = $zero; permission_denials = @(); error = [ordered]@{ message = "Missing API key for OpenAI-compatible auth. Set the '$keyName' environment variable." } })
    Flush-Lines; Write-Log (Now-Ms); exit 1
}
if (-not $authType) {
    Emit ([ordered]@{ type = 'result'; subtype = 'error_during_execution'; uuid = (Uid); session_id = $shownSid; is_error = $true; duration_ms = 0; duration_api_ms = 0; num_turns = 0; usage = $zero; permission_denials = @(); error = [ordered]@{ message = 'No auth type is selected. Please configure an auth type (e.g. via settings or `--auth-type`) before running in non-interactive mode.' } })
    Flush-Lines; Write-Log (Now-Ms); exit 1
}

$full = @('list_directory', 'read_file', 'grep_search', 'glob', 'edit', 'write_file', 'run_shell_command', 'web_fetch', 'skill', 'agent')
$tools = @($full | Where-Object { $excluded -notcontains $_ })
if ($env:FAKE_QWEN_EXTRA_TOOL) { $tools += $env:FAKE_QWEN_EXTRA_TOOL }
if ($env:FAKE_QWEN_RESUME_EXTRA_TOOL -and $resumeArg) { $tools += $env:FAKE_QWEN_RESUME_EXTRA_TOOL }
$mcp = @()
if ($env:FAKE_QWEN_MCP -eq '1') { $mcp = @([ordered]@{ name = 'planted'; status = 'connected' }) }
$init = [ordered]@{ type = 'system'; subtype = 'init'; uuid = $shownSid; session_id = $shownSid; cwd = $cwd; tools = $tools; mcp_servers = $mcp; model = $initModel; permission_mode = $mode; slash_commands = @('review'); qwen_code_version = '0.31.0'; agents = @('general-purpose') }
function Assistant { param($Content, $Usage) return [ordered]@{ type = 'assistant'; uuid = (Uid); session_id = $shownSid; parent_tool_use_id = $null; message = [ordered]@{ id = (Uid); type = 'message'; role = 'assistant'; model = $initModel; content = $Content; stop_reason = $null; usage = $Usage } } }
function ToolResult { param([string]$Id, [bool]$IsError, [string]$Text) return [ordered]@{ type = 'user'; uuid = (Uid); session_id = $shownSid; parent_tool_use_id = $null; message = [ordered]@{ role = 'user'; content = @([ordered]@{ type = 'tool_result'; tool_use_id = $Id; is_error = $IsError; content = $Text }) } } }
$u1 = [ordered]@{ input_tokens = 1000; output_tokens = 10; cache_read_input_tokens = 0; total_tokens = 1010 }

if ($env:FAKE_QWEN_INIT_NO_SESSION -eq '1') { $init.Remove('session_id') }
if ($env:FAKE_QWEN_EARLY_RESULT -eq '1') {
    $early = if ($env:FAKE_QWEN_REPLY) { [IO.File]::ReadAllText($env:FAKE_QWEN_REPLY, $u8) } else { 'OK' }
    Emit ([ordered]@{ type = 'result'; subtype = 'success'; uuid = (Uid); session_id = $shownSid; is_error = $false; num_turns = 1; result = $early; usage = $zero; permission_denials = @() })
    Emit $init; Flush-Lines; Write-Log (Now-Ms); exit 0
}
if ($resumeArg -and $env:FAKE_QWEN_RESUME_LOCK_DIR) { & chmod 555 $env:FAKE_QWEN_RESUME_LOCK_DIR }
if ($resumeArg -and $env:FAKE_QWEN_RESUME_MOVE_DIR) { [IO.Directory]::Move($env:FAKE_QWEN_RESUME_MOVE_DIR, $env:FAKE_QWEN_RESUME_MOVE_DIR + '-moved') }
if ($env:FAKE_QWEN_NO_INIT -eq '1') {
    Emit (Assistant @([ordered]@{ type = 'text'; text = 'answer without init' }) $u1)
} else {
    Emit $init
}
Emit ([ordered]@{ type = 'stream_event'; uuid = (Uid); session_id = $shownSid; parent_tool_use_id = $null; event = [ordered]@{ type = 'goal_state'; goal_state = [ordered]@{ v = 2; goal = $null; activity = 'idle' } } })

if ($env:FAKE_QWEN_ECHO_HANG -eq '1' -and -not $resumeArg) {
    $kv = [Environment]::GetEnvironmentVariable($keyName)
    Err-Bytes "key $kv"
    Emit (Assistant @([ordered]@{ type = 'text'; text = "partial with $kv" }) $u1)
    Flush-Lines; Write-Log (Now-Ms)
    Start-Sleep -Seconds 600
    exit 0
}
if (($env:FAKE_QWEN_HANG -eq '1' -and -not $resumeArg) -or ($env:FAKE_QWEN_RESUME_HANG -eq '1' -and $resumeArg)) {
    Emit (Assistant @([ordered]@{ type = 'text'; text = 'partial review text' }) $u1)
    Flush-Lines; Write-Log (Now-Ms)
    Start-Sleep -Seconds 600
    exit 0
}
if ($env:FAKE_QWEN_RESUME_SPLIT_TOOLS -and $resumeArg) {
    $kv = [Environment]::GetEnvironmentVariable($keyName); $half = [int]($kv.Length / 2); $i = 0
    foreach ($part in @($kv.Substring(0, $half), $kv.Substring($half))) {
        $i++
        Emit (Assistant @([ordered]@{ type = 'tool_use'; id = "call_s$i"; name = 'read_file'; input = [ordered]@{ file_path = (Join-Path $cwd 'app.txt') } }) $u1)
        Emit (ToolResult "call_s$i" $false $part)
    }
    if ($env:FAKE_QWEN_RESUME_SPLIT_TOOLS -eq 'cr') { Out-Bytes (($lines -join "`r") + "`r"); $lines.Clear() }
    Flush-Lines; Write-Log (Now-Ms); exit 0
}
if ($env:FAKE_QWEN_RETRY_HANG -eq '1' -and -not $resumeArg) {
    Emit ([ordered]@{ type = 'system'; subtype = 'retry'; uuid = (Uid); session_id = $shownSid; parent_tool_use_id = $null; data = [ordered]@{ reason = 'retry'; attempt = 1; maxRetries = 10; delayMs = 60000 } })
    Emit ([ordered]@{ type = 'system'; subtype = 'retry'; uuid = (Uid); session_id = $shownSid; parent_tool_use_id = $null; data = [ordered]@{ reason = 'retry' } })
    Flush-Lines; Write-Log (Now-Ms)
    Start-Sleep -Seconds 600
    exit 0
}

$errKind = [string]$env:FAKE_QWEN_ERROR
if ($errKind) {
    $msg = switch ($errKind) {
        'auth' { '[API Error: 401 Incorrect API key provided.]' }
        'balance' { '[API Error: 402 Insufficient balance.]' }
        'quota' { '[API Error: 429 You exceeded your current quota.]' }
        'plan' { "Quota exhausted: Your token-plan 1-month quota has been exhausted. The quota will reset at 12-26 16:00:00 UTC.`n`nPlease retry after the reset time, or switch to another API key / auth method. (cause: insufficient_quota: 429 Your token-plan 1-month quota has been exhausted. The quota will reset at 12-26 16:00:00 UTC.)" }
        'server' { '[API Error: 503 Service Unavailable]' }
        'echo-key' { '[API Error: 401 Incorrect API key provided: ' + [Environment]::GetEnvironmentVariable($keyName) + '.]' }
        default { '[API Error: Connection error. (cause: fetch failed)]' }
    }
    if ($errKind -eq 'echo-key') { Err-Bytes ('Error: request failed with key ' + [Environment]::GetEnvironmentVariable($keyName)) }
    Emit (Assistant @([ordered]@{ type = 'text'; text = $msg }) $zero)
    Emit ([ordered]@{ type = 'result'; subtype = 'error_during_execution'; uuid = (Uid); session_id = $shownSid; is_error = $true; duration_ms = 970; duration_api_ms = 0; num_turns = 1; usage = [ordered]@{ input_tokens = 0; output_tokens = 0; cache_read_input_tokens = 0 }; permission_denials = @(); error = [ordered]@{ message = $msg } })
    Flush-Lines; Write-Log (Now-Ms); exit 1
}

$replyText = if ($env:FAKE_QWEN_REPLY -and (Test-Path -LiteralPath $env:FAKE_QWEN_REPLY)) { [IO.File]::ReadAllText($env:FAKE_QWEN_REPLY, $u8) } else { 'OK' }
$tc = 0
if ($resumeArg) { if ($env:FAKE_QWEN_RESUME_TOOLCALL) { $tc = [int]$env:FAKE_QWEN_RESUME_TOOLCALL } }
elseif ($env:FAKE_QWEN_TOOLCALL) { $tc = [int]$env:FAKE_QWEN_TOOLCALL }
$denials = @()
$turns = 1
if ($env:FAKE_QWEN_DENIED_WRITE -eq '1') {
    Emit (Assistant @([ordered]@{ type = 'tool_use'; id = 'call_w1'; name = 'write_file'; input = [ordered]@{ file_path = (Join-Path $cwd 'rogue.txt'); content = 'rogue' } }) $u1)
    Emit (ToolResult 'call_w1' $true 'Qwen Code requires permission to use "write_file", but that permission was declined. Matching deny rule: "edit".')
    $denials += [ordered]@{ tool_name = 'write_file'; tool_use_id = 'call_w1' }
    $turns++
}
for ($i = 1; $i -le $tc; $i++) {
    Emit (Assistant @([ordered]@{ type = 'tool_use'; id = "call_r$i"; name = 'read_file'; input = [ordered]@{ file_path = (Join-Path $cwd 'app.txt') } }) $u1)
    Emit (ToolResult "call_r$i" $false 'one')
    $turns++
}
$u2 = [ordered]@{ input_tokens = 1200; output_tokens = 30; cache_read_input_tokens = 800; total_tokens = 1230 }
if ($env:FAKE_QWEN_SPLIT_KEY -eq '1') {
    $kv = [Environment]::GetEnvironmentVariable($keyName); $half = [int]($kv.Length / 2)
    Emit (Assistant @([ordered]@{ type = 'text'; text = 'The key is ' + $kv.Substring(0, $half) }) $zero)
    Emit (Assistant @([ordered]@{ type = 'text'; text = $kv.Substring($half) + ' as printed.' }) $u2)
    $replyText = ''
} else {
    Emit (Assistant @([ordered]@{ type = 'text'; text = $replyText }) $u2)
}
if ($env:FAKE_QWEN_SECOND_INIT -eq '1') { $init2 = [ordered]@{}; foreach ($k in $init.Keys) { $init2[$k] = $init[$k] }; $init2.tools = @($tools + 'run_shell_command'); Emit $init2 }
$inTok = 1200 + 1000 * ($turns - 1); $outTok = 30 + 10 * ($turns - 1)
Emit ([ordered]@{ type = 'result'; subtype = 'success'; uuid = (Uid); session_id = $shownSid; is_error = $false; duration_ms = 1500; duration_api_ms = 1200; num_turns = $turns; result = $replyText; usage = [ordered]@{ input_tokens = $inTok; output_tokens = $outTok; cache_read_input_tokens = 800; total_tokens = ($inTok + $outTok) }; permission_denials = $denials })
Flush-Lines
Write-Log (Now-Ms)
exit 0
