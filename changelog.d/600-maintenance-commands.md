- **Project maintenance:** `compress_project` lists and, with `dry_run` false, removes in
  one undo step what the project no longer uses (parts nothing names, unused structure
  identifiers, translations, property arrangements and unknown property values); what a
  revision shows stays. `remove_resolved_state` drops accepted check messages no finding
  matches any more, and `reorganize_project` rewrites a project folder in the current
  layout after keeping a copy beside it. The editor offers the first two under Project
  data › Project maintenance ([#600](https://github.com/nilres/OpenECraft/issues/600)).
- **Fixed:** removing the unused parts of the project (Parts, and `compress_project`)
  kept only the parts of devices and removed those of enclosures, mounting rails, ducts,
  cable glands and cables; it now keeps every part the project names.
