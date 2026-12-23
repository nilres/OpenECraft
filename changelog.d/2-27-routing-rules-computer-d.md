- **Routing rules for a wire (roadmap 2.27):** a rule leads a wire through chosen cable
  ducts and routing paths, or round them, and the duct fill and the wire length follow. The
  rules are one ordered list in the project: where two disagree, the higher one wins. A step
  whose duct is deleted or cannot be reached is skipped, and the new check *Routing rules*
  reports it. The commands are `add_route_rule`, `edit_route_rule`, `move_route_rule`,
  `remove_route_rule` and `list_route_rules`. Versions up to 0.1.7 refuse a project with a
  routing rule.
