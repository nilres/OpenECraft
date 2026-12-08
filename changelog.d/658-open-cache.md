- **Project folders open faster the second time** ([#658](https://github.com/nilres/OpenECraft/issues/658)):
  after opening or saving a project folder, the published builds (built with a build ID)
  keep the project they read in `.cache/` inside the folder. The next open takes the
  project from there when no file changed since, instead of reading and converting every
  file; a file changed by git, another program, another user or an edit in the editor, a
  cache of another version or build, a copied or damaged cache are all noticed, and the
  files are read as before. An older format and a tool that only reads a folder keep no
  cache. The cache can always be deleted, is ignored by git (`.cache/` holds a `.gitignore`
  of its own), keeps a file per user, so users of a folder on a share do not write over
  each other's, and never goes into an archive or backup. *Help › About OpenECraft* shows
  the build of the program (the commit for the published builds).
