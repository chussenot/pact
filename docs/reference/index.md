---
title: Reference
description: Information-oriented pages — every command, flag, exit code and JSON shape, the per-check documentation for pact audit, and the pact ui, MCP and telemetry surfaces.
audience: everyone
---

# Reference

Reference pages are for **looking a fact up**: a flag, an exit code, a JSON field,
the name of an audit check. They are organised for lookup rather than for reading
end to end — one entry per thing, in a repeatable shape — and they say what is
true, not why it is that way.

- **[CLI reference](cli.md)** — every command, flag, exit code and `--json` shape,
  including which commands are for agents and which are for you.
- **[pact plan](plan.md)** — the wave-plan manifest and `pact plan lint`: the
  format, the fields, and what makes a plan invalid.
- **[pact audit](audit.md)** — what each check proves, what the summary counts,
  and what the whole surface deliberately cannot see.
- **[pact ui](tui.md)** — the four screens, the drill-in stack, keybindings, and
  the doctor check table.
- **[MCP server](mcp.md)** — the optional read-only server: its seven tools, and
  why it cannot write.
- **[Telemetry](telemetry.md)** — the optional OpenTelemetry export: exactly what
  leaves the machine and what never does.

Every page here describes the binary as built with all features on, which is what
`mise run install` gives you; `ui` and `mcp` are off in a default `cargo build`.
For why a command is shaped the way it is, the matching page in
[Explanation](../explanation/index.md) carries the argument and the evidence. For
the steps of a task rather than the facts about it,
[How-to guides](../how-to/index.md).
