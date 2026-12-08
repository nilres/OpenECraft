- **Project creation, opening and copying (F01.5):** a project file or folder dropped onto
  a window replaces the project of that window (after the questions about unsaved changes
  and an older format; the file of another program an importer reads too). In the browser
  only files can be dropped and *Save* downloads a dropped project again; on Linux dropping
  needs X11 or XWayland (start the program with `WAYLAND_DISPLAY` unset) until the window library supports it under Wayland. *File › Copy project…* saves a copy under another name holding the whole
  project, the project without reports, the header data only or the header data with the
  interactive pages; the project database copies the selected projects into a folder with
  the same choice, and `copy_project` does both on the command line. A project name may
  hold any character: the file of a copy is named without the characters file systems
  refuse, and a name given to a copy's file on the command line is refused with a list of
  them. The recent projects show the day they were last opened and how they are stored,
  and can be pinned to the top of the list. A project started from a template asks for its
  creator and date (filled with the template's creator, otherwise the user's name, and today; left blank, the template's creator and today), and the templates used lately come
  first; `new_project` takes `--creator` and `--date` (#696).
