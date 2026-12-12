- **More tools in the editor's MCP server:** an agent working on the project open in the
  editor can now take back and bring again its steps (`undo`, `redo`, in the editor's
  own history), assign parts (`assign_part`, from the project and the built-in catalog),
  read the tables (`table_get`), read and change the project properties (`project_info`,
  `set_project_info`) and put the project logo into a title block
  (`add_title_block_image`); each change shows at once and is one undo step. The tools
  of the headless server the editor leaves out (opening and saving files, the parts
  server, Autodesk Vault) are named by `find_tools` and `describe_tool` with why,
  instead of "unknown tool" (#890).
