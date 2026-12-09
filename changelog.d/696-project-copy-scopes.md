- **Project creation, opening and copying (F01.5):** a project file or folder dropped onto
  a window replaces the project of that window (after the questions about unsaved changes
  and an older format; the file of another program an importer reads too). In the browser
  only files can be dropped and *Save* downloads a dropped project again; on Linux dropping
  needs X11 or XWayland until the window library supports it under Wayland (start the
  program with `WAYLAND_DISPLAY` unset, the Flatpak with `flatpak run --nosocket=wayland
  --socket=x11 io.github.nilres.OpenECraft`). *File › Copy project…* saves a copy under
  another name holding the whole project, the project without reports, the header data
  only or the header data with the interactive pages; the project database copies the
  selected projects into a folder with the same choice, and `copy_project` does both on
  the command line. The copy of a project folder keeps its models (an entire copy its
  history too); the copy of an archive is dated the day of the copy and its comment says
  whose copy it is. Files and folders named after a project (*Save as*, exports, the
  vault, subprojects, new project folders and copies) are now named after it with `_`
  only in place of the characters file systems refuse and of `;`
  (`\ / : * ? " < > | ;`), without dots or spaces at the start or end: `Line 1 (A&B)` is
  saved as `Line 1 (A&B).oec`, no longer as `Line_1__A_B_.oec`, and a dot in a name is no
  extension (`Line 4.2` becomes `Line 4.2.oecproj`). A name given to a copy on the command
  line is refused with a list of such characters. The recent projects show the day they
  were last opened and how they are stored, and can be pinned to the top of the list. A
  project started from a template asks for its creator and date (filled with the
  template's creator, otherwise the user's name, and today; left blank, the template's
  creator and today), and the templates used lately come first; `new_project` takes
  `--creator` and `--date` (#696).
