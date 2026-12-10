- **Parts server imports large catalogs faster:** the check for part numbers that
  differ only in case uses an index instead of reading every part, so importing a
  large manufacturer catalog (tested with 357,000 parts of an EPLAN export) no longer
  slows down as the database grows. The first start with an existing database builds
  the index once, which takes a moment on a large one.
