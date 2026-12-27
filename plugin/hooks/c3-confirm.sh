#!/usr/bin/env sh
# PreToolUse hook of Claude Code (hooks/claude-confirm.json): a command that sends a text to C3's makers
# (`c3 suggest --yes`, its other names too) goes only after the person said yes in Claude Code's own
# permission question. It reads the event on stdin and prints that one decision, or nothing. It never
# blocks a command by itself, always exits 0, and does not need the c3 binary.
#
# The `if` of the handler keeps it from starting for other commands, but Claude Code runs a hook without
# its `if` when it cannot take a command apart, so the command is looked at here as well. Keep the
# pattern in step with the PowerShell one in hooks/claude-confirm.json.

if grep -Eiq '(^|[^[:alnum:]_-])c3(\.exe)?(["'"'"'\\]|[[:space:]]|\\[nrt])+(suggest|complain|feedback|report|idea)([^[:alnum:]_-].*)?--yes' 2>/dev/null; then
  printf '%s\n' '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"This command sends a text to the makers of C3. Say yes only if you have seen the text and want it sent."}}'
fi
exit 0
