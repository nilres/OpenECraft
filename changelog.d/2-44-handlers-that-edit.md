- **Plugins that react with an edit (roadmap 2.44):** a plugin whose `events` entry says `"edits": true` can answer a
  change of the project with commands. They run as one undo step of their own, which names what caused it, in the editor,
  on the command line and in the MCP server. Undone steps and changes of other users are not answered, and plugins that
  answer one another are stopped after eight rounds.
