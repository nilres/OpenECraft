- **Routing paths join cable ducts (roadmap 2.27):** a routing path drawn over the
  mounting plate now joins the cable ducts it lies in or comes within 5 mm of, and other
  paths it meets. Wires and hoses that run in ducts take it from duct to duct, and wire
  lengths and duct fill follow every change of it. A path can be closed and can have a set
  length; the new command `edit_routing_path` changes a path. In a project in which a path
  already links ducts, wires, lengths and duct fill can change: close the path, or limit
  its kind or classes, to keep them out. Versions up to 0.1.7 refuse a project with a closed
  path or a set length.
