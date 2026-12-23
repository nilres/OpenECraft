- **Scripts that run after a change (roadmap 2.44):** a stored script with `on` runs by itself after the changes it names,
  for example after every symbol placed, and gets the ids of what changed. Because scripts come with the project, none does
  so unless allowed: the command line and the MCP server read the allowed names from `OPENECRAFT_SCRIPT_TRIGGERS`; the
  editor asks the first time and remembers the script as it is.
