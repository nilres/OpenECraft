- **Releases and safety sign-offs stay with a person:** scripts, plugins and AI agents can no longer release a revision,
  change or delete a released one, accept a finding of a safety check, sign the inspection report or enter its OK and Not
  OK answers, or take a protection off. They still prepare: a draft of the next revision, measured values, and suggestions
  a person confirms in the check settings. Nothing changes for people in the editor.
- **What programs may change of the check settings** is a setting of the project (*Check settings › Programs and AI
  agents*): everything (the default), only suggestions for safety checks, lower performance levels of safety functions and rule sets, or only suggestions. Every change
  a program makes is recorded with the value before, also of the data the safety checks work with, and the *Revisions* pane lists them
  before the next release, below every safety check that is off or lowered now, whoever changed it.
- **An inspection report signed earlier** shows its signature as *Out of date* when the project gives other verdicts or limits since.
- **AI agents over MCP** write a project over no other existing one, and repair a project folder only as it was last saved. Exports, reports and
  libraries of the command line are never written over a project or its own files, nor as new files into its own folders
  (`pages/`, `data/`, `documents/`, `files/` and the like).
- **Merging a branch** lists the releases and sign-offs it brings before the merge.
- **For existing scripts:** `accept_message` for safety findings, `inspection_report` with names, answers, limits or a signature,
  `edit_revision` and `delete_revision` of a released revision, `set_protection` with `off`, the project's `revision` once something is released, the approval texts of title blocks, a measured value
  that a tester answers for, `set_setting_level` for `project.identity`, and
  `start_revision` in a project without a released revision now fail with the error kind `refused` when no terminal is
  attached. At a terminal the command line asks and runs them after `yes`. A script that accepts other findings has to
  leave out `user`: the acceptance names the program.
