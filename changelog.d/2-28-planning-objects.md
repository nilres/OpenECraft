- **Planning objects with a level of detail (roadmap 2.28):** besides segments, the
  pre-planning holds functions, loops, containers and connection plans, created with the
  command `create_planning_object` in a segment or in a container of it (a function is
  refused as parent). Segments and planning objects have a level of detail
  (`set_planning_level`), shown in the pre-planning pane; the check `preplanning` reports a
  level above the setting `project.max_planning_level` (3 without a value). Older versions
  refuse a project that uses them.
