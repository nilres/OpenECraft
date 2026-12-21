- **Agent skill set:** `skill/` tells an AI agent how the files of a project folder are made (a context file per kind
  of file with its rules and commands) and the steps to follow when editing them by hand; `skill/scripts/validate.sh`
  and `validate.ps1` validate a project with the engine, and CI runs them on the demo and every example project.
  The tool `check` takes `fail_on` (`error` or `warning`) and then fails when such a message is open.
