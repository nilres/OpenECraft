- **Batches for scripts and agents:** the tool `batch` of the command line, the MCP server
  and the editor's MCP server runs commands one after another as one change
  (`--steps '[{"command": "set_page", "args": {"page": "1", "description": "Power"}}, …]'`): one undo step, and
  the analysis, the report pages that follow the project and the files of a project folder
  are brought up to date once, after the last command, instead of after every one. When a
  command fails, the whole batch is taken back and the error names the step.
