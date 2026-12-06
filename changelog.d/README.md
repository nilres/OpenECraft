# Changelog fragments

On `develop`, a pull request with a user-visible change adds a
file `changelog.d/<branch-key>.md` instead of editing `CHANGELOG.md`, so pull requests
built in parallel do not conflict there. A fragment holds one or more bullets written
as in `CHANGELOG.md`:

```markdown
- **Short title:** what changed for the user, in plain words.
```

Before a release, or before a pull request to upstream, `python changelog.d/assemble.py`
moves every fragment (in file name order) to the top of the first section of
`CHANGELOG.md` and deletes the fragments; read the result as release notes.
