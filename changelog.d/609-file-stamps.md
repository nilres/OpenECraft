- **Changes of other programs found more reliably** ([#609](https://github.com/nilres/OpenECraft/issues/609)):
  a split project (`.oecp`) now also notices an edit of the same size made in the same
  time step as its own save, and a linked file whose target changed or is gone; its
  saves write into the target of a linked file instead of replacing the link. Its stamps
  of an older version are compared once at the first save, and an older version reading
  the stamps of this one compares every file instead of trusting them. A project folder
  records BLAKE3 hashes in `journal/folded.json` beside the SHA-256 ones, so an older
  version still sees only the files really changed, and keeps links when it saves;
  reading a project writes nothing into its folder.
