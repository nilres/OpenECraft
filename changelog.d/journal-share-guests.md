- **Project folders on a network share:** the first editor that opens a project folder on a
  network share (a `\\server\share` path, a mapped drive or a network mount on Linux) hosts it,
  and the editors that open it next join it over the network instead of writing its files beside
  it. OpenECraft 0.1.7 and earlier take no part in this: they neither join nor notice the host and
  write their own files beside it, so nobody may have the folder open with them meanwhile. The
  connections use the Noise Protocol Framework, a published design. Each connection is encrypted with keys of its own (forward secrecy), and each computer
  proves a key of its user kept on that computer, never on the share. Whoever may read the share
  may ask to join; the hosting editor asks its user "A computer asks to join … as editor" with a code
  shown on both screens (comparing it is optional): an editor each time it joins, a
  reader once per project, the same user on the same computer never. Both sides remember the computers they met
  and warn when a known name comes with another key, or a known key with another name (Collaboration > Known computers removes
  them, and ends the editing of a computer let in before). Only an editor that can also write to the folder may change the project, the others
  follow it. The user of an MCP server that hosts a folder lets computers in with
  `openecraft-cli share_approve`; an agent may do it only with the setting
  `OPENECRAFT_AGENTS_APPROVE_JOINS=true`. Every
  change is on the share before the others see it. When the hosting editor closes, another takes
  over at once; when its computer stops answering, the next one takes over after two minutes. An
  editor that wakes up after that writes nothing more: it follows the new host and sends it the
  changes it made meanwhile, and so do the editors that followed it. A program that opens the
  folder as one on its own computer joins the host on the share instead of writing beside it. An
  editor that can neither host the folder nor reach its host (the share fails for a moment)
  writes nothing to it, says so and tries again every two seconds.
