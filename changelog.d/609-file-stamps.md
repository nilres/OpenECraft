- **Changes of other programs found more reliably** ([#609](https://github.com/nilres/OpenECraft/issues/609)):
  a project folder or split project now also notices an edit of the same size made in
  the same time step as its own save, and a linked file whose target changed. The hashes
  of `journal/folded.json` are BLAKE3; the SHA-256 hashes stay beside them, so an older
  version still sees only the files really changed. A split project restored with the
  stamps of an older version compares its files once at its first save.
