- **Check of hand-edited project files:** the command line and the MCP server have a tool
  `check_files` that checks the files of a project folder or split project and names
  each problem with its file and line: files that do not parse or hold both sides of a
  merge conflict, a project that does not open from them, keys written more than once,
  IDs that are malformed or used twice, references to objects the files do not have, IDs of a client number without its file in `data/clients/` and records in
  another file than the one their key or ID names, also as JSON for scripts and agents
  (part of #525).
