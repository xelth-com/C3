# Codex CLI coordinator host review

Review only the committed Codex coordinator changes in the attached v0.2.7..v0.2.8 release range. Inspect the patch and the corresponding source. Check host detection precedence and the boundary between session markers and operator settings. Check the shipped native hook config, bounded input, the child fast path and the waiting advice. Verify that role isolation and the documented MCP environment forwarding match the implementation. Look for regressions in the other hosts and for version or packaging skew.

Empirical evidence from Windows and codex-cli 0.169.0: the standalone full-access shell reported job breakaway = yes for a delayed local fixture. A later shell call observed a usable result and exit 0. Native app-server enumeration with the documented config exposed 20 C3 tools in a coordinator and 10 in a C3 child. The native plugin enumerated five skills and a SessionStart hook requiring user trust.

Give a concrete verdict. For each actionable finding include the file, the failing scenario and the smallest correction. Read-only review. Do not write files.
