- **File tools for hand-edited project files:** the command line and the MCP server
  have three tools for the files of a project folder or split project. `fmt` writes
  files edited by hand or by an agent in the form the editor writes them (one property
  per line; keys in the writer's order and defaults left out in the files the merge
  driver reads by their type: pages, devices, cables, ...) without changing what they
  hold; `fmt --check` lists the files that are not in this form and fails. `show_file`
  prints a file with the name after every object ID, and `find_device` finds the file
  and line of a device by its full tag (`=PLANT+CAB1-K1`) or its name (`-K1`).
