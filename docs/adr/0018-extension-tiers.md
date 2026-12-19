# ADR 0018: Extensions in three tiers on one command API

| | |
| --- | --- |
| **Status** | Proposed |
| **Roadmap item** | [D-C3](../roadmap/decisions.md#d-c3); items [2.50](../roadmap/phase-2-object-model.md#2-50), [2.51](../roadmap/phase-2-object-model.md#2-51), [2.52](../roadmap/phase-2-object-model.md#2-52), [2.53](../roadmap/phase-2-object-model.md#2-53); issue #1128 |

## Context

Code that is not part of OpenECraft reaches a project in three ways, planned separately:

- **External (process) plugins** exist: a folder with `plugin.json` and a program in any language, loaded into the
  running editor (`docs/plugins.md`). They run with the rights of the user and not in the browser.
- **Report code steps** (plan 3.20, PR 3): a report definition hands one step to code that the format language cannot
  express. Today that code is Rust compiled into OpenECraft, or a plugin.
- **Code mode** ([2.50](../roadmap/phase-2-object-model.md#2-50)): an agent writes a short program that calls many
  commands and runs it in a sandbox ([automation.md](../architecture/automation.md#code-mode)).

[ADR 0007](0007-format-language.md) rejected a general scripting language inside formats (unbounded cost, platform
differences, no dependency recording). Without one decision these three grow two sandboxes and three ways to run many
commands. The current plugins also lack what a team needs to use them: installing and updating, a company-wide set,
knowing what a plugin may do before it runs, and knowing which plugins an API change breaks.

EPLAN has C# scripts loaded into the running program and .NET API add-ins, both with the rights of the program
([E-24-013](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/24-automation.md)),
and no code inside reports.

## Decision

**Three tiers of extension, one API.** Every tier calls the same command registry of `openecraft-api`: typed
parameters, typed operations, undo, the rights of the caller checked per command. A command written once is available
to every tier and to the editor, the command line and MCP. General features keep going into OpenECraft itself
(built-in Rust plugins); the tiers are for what does not belong upstream.

| Tier | Made how | Used for | Runs on | Trust |
| --- | --- | --- | --- | --- |
| **1. Process plugin** (exists) | A folder with `plugin.json` and a program in any language, loaded into the running editor, no rebuild | Integrations that need the machine: other programs over .NET or COM (EPLAN, AutoCAD, Excel), databases, ERP clients, vendor SDKs, network drives; existing Python, C# or PowerShell tools wrapped as they are | Desktop, command line, servers | The rights of the user: for plugins the user or the company trusts |
| **2. WASM plugin** ([2.51](../roadmap/phase-2-object-model.md#2-51)) | Rust (or C, C++) compiled to one `.wasm` file, loaded the same way | Mods and shared extensions, report code steps, plugins in the web editor | Desktop (an embedded WebAssembly runtime) and browser (its own WebAssembly), one file for every system | Sandboxed: reaches only the commands and the permissions the host grants it |
| **3. Code mode script** ([2.50](../roadmap/phase-2-object-model.md#2-50)) | A short program written and run at once, no build; saved as a stored script when accepted | Many commands as one batch, one undo step, an optional dry run | Desktop and browser | Sandboxed, with a step budget and a memory limit |

- **Formats stay declarative.** ADR 0007 stands: a report that needs code names a registered step of tier 1 or tier 2,
  never inline script. Tier 3 is for programs that drive commands, not for formats.
- **Tier 3's language is JavaScript** in an engine embedded in Rust that also builds for the browser, because models
  write it reliably. Item 2.50 names the engine and states what `run_code` adds over the MCP `batch` and `run_script`
  tools; whichever becomes redundant is retired, so agents keep one way to run many commands.
- **One manifest for tiers 1 and 2.** `plugin.json` says which kind the plugin is (`run` for a program, `wasm` for a
  module), its version, the API versions it supports and, for a WASM plugin, the permissions it asks for.

**What every tier gets** ([2.52](../roadmap/phase-2-object-model.md#2-52), [2.53](../roadmap/phase-2-object-model.md#2-53)):

1. **Distribution.** Install from a folder, a URL or a Git repository (`openecraft plugin install <repo>[/folder]`),
   with a version, an update check and uninstall, in the editor and on the command line. An index of public plugins
   can follow.
2. **Company rollout.** A company plugin set: plugins and versions listed at the company settings level, loaded by
   every workstation, so a team gets the same tools without installing them one by one.
3. **Trust.** Before a plugin first loads, the editor shows who made it and what it may do (a process plugin:
   everything the user may; a WASM plugin: the permissions it asks for). A plugin of the company set, or one signed by
   a key the company trusts, loads without the question.
4. **Compatibility.** The manifest names the range of `API_VERSION` it supports; the host refuses a plugin outside it
   with a message at load, not at its first call, and `docs/plugins.md` lists what changed in each API version.

## Consequences

- One security model: the sandbox of tiers 2 and 3 and the command rights apply alike; only tier 1 runs with the
  rights of the user, and the trust question says so.
- The web editor gets plugins (tier 2) and code mode (tier 3); process plugins stay desktop and server only.
- Report code steps can ship as WASM plugins instead of needing a build of OpenECraft.
- Two engines are embedded (a WebAssembly runtime on desktop, a JavaScript engine everywhere); both are chosen in
  their items with their size in the web build measured.
- 2.50 and plan 3.20 PR 3 wait for this decision.

## Alternatives considered

- **Process plugins only.** Already there and enough for trusted desktop tools, but no plugins in the browser, no safe
  plugin from an unknown author, and one build per system.
- **WASM only.** Safe and portable, but integrations with other programs (EPLAN, AutoCAD, Excel, ERP clients) and
  existing Python or C# tools would need rewriting, and the host would have to grant files and the network piece by
  piece.
- **Rhai instead of JavaScript for tier 3.** Written in Rust and small, but models write it less reliably than
  JavaScript.
- **Everything built into OpenECraft.** Right for general features; wrong for company rules, private integrations and
  customer-specific reports, which do not belong in the open-source program.
