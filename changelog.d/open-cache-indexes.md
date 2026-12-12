- **Project folders open a little faster from their cache**: the cache in `.cache/` also
  keeps what preparing a project for editing derives from its files (the counter of
  object IDs), so an open from the cache no longer derives it again; after files changed
  it is derived as before. With `OPENECRAFT_CACHE_LOG` set, every open of a project folder
  prints how long each of its steps took.
