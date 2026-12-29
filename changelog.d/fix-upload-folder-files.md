- **The parts server leaves other files in its upload folder alone:** at its start it
  removes only the uploads an earlier run left in `<data>.uploads` (`upload-<number>.edz`),
  no longer every file there, and an upload does not write over a file of that name (#2282).
