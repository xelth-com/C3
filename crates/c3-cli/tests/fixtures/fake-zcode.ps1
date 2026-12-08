# FAKE zcode (ZCode GLM CLI headless) for the c3 zcode_engine test suite.
# Controlled via FAKE_ZCODE_* env vars:
#   FAKE_ZCODE_ARGV_LOG=<path>
#   FAKE_ZCODE_REPLY=<file>
#   FAKE_ZCODE_RESUME_REPLY=<file>
#   FAKE_ZCODE_TOOLCALL=1
#   FAKE_ZCODE_RESUME_TOOLCALL=<n>
#   FAKE_ZCODE_SESSION=<id|other|bad>
#   FAKE_ZCODE_ERROR=<text>
#   FAKE_ZCODE_EXIT=<n>
#   FAKE_ZCODE_WRITE=<rel>
$ErrorActionPreference = 'Stop'
$u8 = New-Object System.Text.UTF8Encoding($false)
$raw = [string]$env:FAKE_ZCODE_ARGS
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
elseif ($argv -ccontains '-p') { $kind = 'turn' }

$pointer = Get-Flag '-p'
$cwdArg = Get-Flag '--cwd'
$mode = Get-Flag '--mode'
$disallowed = Get-Flag '--disallowed-tools'
$resume = Get-Flag '--resume'

$promptFile = ''
if ($pointer -match 'Your brief is the file (.+?)\. Read it completely') {
    $promptFile = $Matches[1]
}
$personalPath = [string]$env:ZCODE_PERSONAL_PROVIDER_CONFIG_FILE
$personalText = if ($personalPath -and (Test-Path -LiteralPath $personalPath)) { [IO.File]::ReadAllText($personalPath, $u8) } else { '' }
# (0.2.16) who may open the provider file and its folder: names only, no content
function Get-AclSummary {
    param([string]$Path)
    if (-not $Path -or -not (Test-Path -LiteralPath $Path)) { return $null }
    try {
        # the .NET call, not Get-Acl: its module may not load when PSModulePath comes from pwsh 7
        $acl = (Get-Item -LiteralPath $Path -Force).GetAccessControl()
        $me = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
        $rules = @($acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier]))
        return [ordered]@{
            protected = [bool]$acl.AreAccessRulesProtected
            rules = $rules.Count
            inherited = @($rules | Where-Object { $_.IsInherited }).Count
            others = @($rules | Where-Object { $_.IdentityReference.Value -ne $me }).Count
            owner_is_me = ($acl.GetOwner([Security.Principal.SecurityIdentifier]).Value -eq $me)
        }
    } catch { return [ordered]@{ error = $_.Exception.Message } }
}
$personalAcl = Get-AclSummary $personalPath
$personalDirAcl = if ($personalPath) { Get-AclSummary (Split-Path -Parent $personalPath) } else { $null }

if ($env:FAKE_ZCODE_ARGV_LOG) {
    $envNames = @(Get-ChildItem Env: | ForEach-Object { $_.Name } | Sort-Object)
    $rec = [ordered]@{
        kind = $kind
        argv = $argv
        cwd = (Get-Location).Path
        cwd_arg = $cwdArg
        mode = $mode
        disallowed = $disallowed
        resume = $resume
        pointer = $pointer
        prompt_file = $promptFile
        prompt_exists = ($promptFile -ne '') -and (Test-Path -LiteralPath $promptFile -PathType Leaf)
        personal_cfg_path = $personalPath
        personal_cfg_text = $personalText
        personal_cfg_acl = $personalAcl
        personal_dir_acl = $personalDirAcl
        git_file = Test-Path -LiteralPath (Join-Path (Get-Location).Path '.git') -PathType Leaf
        env = $envNames
    }
    [IO.File]::AppendAllText($env:FAKE_ZCODE_ARGV_LOG, (J $rec) + "`n", $u8)
}

if ($kind -eq 'version') {
    Out-Bytes "0.18.3`n"
    exit 0
}

if ($env:FAKE_ZCODE_ERROR) {
    Err-Bytes ("Error: " + $env:FAKE_ZCODE_ERROR)
    exit 1
}

if ($env:FAKE_ZCODE_WRITE) {
    $wp = Join-Path (Get-Location).Path $env:FAKE_ZCODE_WRITE
    [IO.File]::WriteAllText($wp, "rogue write`n", $u8)
}

$sid = if ($resume) { $resume } else { 'sess_59079dbd-65b3-40f9-954b-a81341f842d4' }
if ($env:FAKE_ZCODE_SESSION -eq 'other') { $sid = 'sess_11111111-2222-3333-4444-555555555555' }
elseif ($env:FAKE_ZCODE_SESSION -eq 'bad') { $sid = '' }

$replyPath = if ($resume -and $env:FAKE_ZCODE_RESUME_REPLY) { $env:FAKE_ZCODE_RESUME_REPLY } else { $env:FAKE_ZCODE_REPLY }
$replyText = if ($replyPath -and (Test-Path -LiteralPath $replyPath)) { [IO.File]::ReadAllText($replyPath, $u8) } else { 'OK' }

$tc = 0
if ($resume) {
    if ($env:FAKE_ZCODE_RESUME_TOOLCALL) { $tc = [int]$env:FAKE_ZCODE_RESUME_TOOLCALL }
} else {
    if ($env:FAKE_ZCODE_TOOLCALL -eq '1') { $tc = 1 }
}

$lines = New-Object System.Collections.Generic.List[string]
for ($i = 1; $i -le $tc; $i++) {
    $lines.Add((J ([ordered]@{
        eventId = "ev-s-$i"; seq = 2 * $i; sessionId = $sid; type = 'session.updated'
        payload = @{ type = 'tool.updated'; toolCallId = "call_$i"; toolName = 'Read'; kind = 'started' }
    })))
    $lines.Add((J ([ordered]@{
        eventId = "ev-e-$i"; seq = 2 * $i + 1; sessionId = $sid; type = 'session.updated'
        payload = @{ type = 'tool.updated'; toolCallId = "call_$i"; result = @{ success = $true }; duration = 12 }
    })))
}
$lines.Add((J ([ordered]@{
    eventId = 'ev-msg'; seq = 50; sessionId = $sid; type = 'session.updated'
    payload = @{ content = $replyText; stopReason = 'stop' }
})))
$usage = [ordered]@{ source = 'provider'; inputTokens = 1800; outputTokens = 54; cacheReadTokens = 900; totalTokens = 1854; reasoningTokens = 9 }
$lines.Add((J ([ordered]@{
    eventId = 'ev-tc'; seq = 51; sessionId = $sid; type = 'turn.completed'
    payload = @{ response = $replyText; usage = $usage; resultType = 'success' }
})))
$lines.Add((J ([ordered]@{
    type = 'result'; sessionId = $sid; turnId = 'turn_1'; response = $replyText; usage = $usage
})))

Out-Bytes (($lines -join "`n") + "`n")
if ($env:FAKE_ZCODE_EXIT) { exit ([int]$env:FAKE_ZCODE_EXIT) }
exit 0
