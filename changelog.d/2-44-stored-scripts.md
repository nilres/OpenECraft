- **Stored scripts (roadmap 2.44):** a project keeps sequences of commands as library items (kind `script`):
  `define_script` checks and stores one with its parameters, conditions and loops, and it runs as the command
  `script_<name>` on the command line, in the MCP server and in `batch`, as one undo step. Every command in it is held to
  the rights of the user and the limits of the MCP server. The editor does not offer them yet. Older versions refuse a
  project that has scripts.
