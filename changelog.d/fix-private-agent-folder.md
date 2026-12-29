- **Agent programs keep their files private:** the files Claude Code, Codex and Gemini CLI
  get from the editor, one of them with the token for the open project, are in the data
  folder of the user instead of the shared temporary folder, readable by the user alone,
  and the one with the token is removed also when the program does not start (#2281). The
  first request of an older chat may fail once, as the program looks for its session in
  the new folder; send it again.
