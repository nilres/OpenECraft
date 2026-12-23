### Added

- Plugins can keep records in the project: data of a kind the plugin declares (`record_kinds`), written with `set_record`
  and `delete_record`, stored in files of its own, undone field by field, compared, and merged by the rule the kind names
  for each field. Without the plugin the records stay and are merged all the same; only editing them needs it.
