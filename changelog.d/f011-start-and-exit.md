- **Start and exit:** *Reopen last project* in *Settings › On startup* is now also the
  setting `project.reopen_last_project` of the settings levels: the user's value counts
  first, then the choice made in Settings, then a workstation or company file, which
  counts while the user never chose there. *Show the page that was open last in the reopened
  project* (`project.reopen_last_page`) opens the page shown when the editor ended, also
  for a server project and after a format upgrade (desktop only). A project file, folder
  or split project of the last session that is gone is told, and the editor starts
  without a project (unsaved changes stay open); a file on a drive or share that is not
  there is not taken for gone. A file `installation.json` (macOS: `/Library/Application
  Support/OpenECraft`, elsewhere beside the program or the `.AppImage`, Linux also
  `/etc/openecraft`; UTF-8 or UTF-16) switches the update check at start off or on for every user of the installation
  ([#765](https://github.com/nilres/OpenECraft/issues/765)).
