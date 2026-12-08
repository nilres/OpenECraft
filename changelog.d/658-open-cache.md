- **Project folders open faster the second time** ([#658](https://github.com/nilres/OpenECraft/issues/658)):
  after opening or saving a project folder, OpenECraft keeps the project it read in
  `.cache/` inside the folder. The next open takes the project from there when no
  file changed since, instead of reading and converting every file; a file changed by git,
  another program or another user, a cache of another version or build, a copied or
  damaged cache are all noticed, and the files are read as before. The cache can always
  be deleted, is ignored by git (`.cache/` holds a `.gitignore` of its own), keeps a file
  per user, so users of a folder on a share do not write over each other's, and never goes
  into an archive or backup. *Help › About* shows the build of the program (the commit for
  the published builds).
