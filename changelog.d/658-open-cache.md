- **Project folders open faster the second time** ([#658](https://github.com/nilres/OpenECraft/issues/658)):
  after opening or saving a project folder, OpenECraft keeps the project it read in
  `.cache/open.bin` inside the folder. The next open takes the project from there when no
  file changed since, instead of reading and converting every file; a file changed by git,
  another program or another user, a cache of another version or build, a copied or
  damaged cache are all noticed, and the files are read as before. The cache can always
  be deleted, is ignored by git (an existing `.gitignore` gets `/.cache/` the first time)
  and never goes into an archive or backup. Help > About shows the build of the program.
