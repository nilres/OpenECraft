- **Standards in order:** a project lists its standards in order (`set_standards --order
  "acme, nfpa"`), and its plot frames, 3D macros, page templates and plot style table are
  looked up in the first standard that has their key, down to General; a kind can have a
  list of its own. `copy_library_item` and `remove_library_item` put items into a standard
  of the list or take them out, `pin_library_item` keeps an item with a standard of its
  list whatever stands in front of it, `resolve_library_item` shows where an item comes
  from and `list_standards` shows the lists, the pins and how many items each standard
  holds. An item a standard shadows is not edited in the project, an import of company
  forms or page templates leaves such items out and names them, and a change of the list
  that would leave pages without their plot frame is refused, naming the pages. Comparing
  two projects shows a difference of their standards, which can be taken over. A new check
  lists the used plot frames taken from a standard further down the list than the first
  that has their kind. A project without a list is General alone and behaves as before;
  one whose standards hold items is written in file format 9, which older versions
  refuse; a shared project changes to it only while no one else has it open.
