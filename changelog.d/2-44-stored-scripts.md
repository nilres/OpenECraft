- **Stored scripts (roadmap 2.44):** a project keeps sequences of commands as library items (kind `script`):
  `define_script` checks and stores one with its parameters, conditions and loops, and it runs as the command
  `script_<name>` on the command line, in the MCP server and in `batch`, as one undo step. Every command in it is held to
  the rights of the user and the limits of the MCP server. The editor lists them with the commands of the plugins,
  and its assistant asks for the commands a script calls. Older versions refuse a project that has scripts.
