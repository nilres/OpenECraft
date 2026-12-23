- **Closed segments in the plant network (roadmap 2.27):** a cable tray, conduit or other
  segment of the plant network can be closed, in the network table of the field wiring or
  with the new command `field_edit_segment`, which changes a segment. No cable is laid in it;
  the cables take another way, and lengths and fill follow. An edit in one hall no longer
  plans the cables of the others again. Where two ways are equally long, the IDs of their
  segments now decide instead of the order in the project, so cables on such ways, and the
  fill there, can change once. All other routes, lengths and fill stay as they were: the
  demo and the example projects have no plant network, and with one laid under each of them
  for the comparison the results are the same as before. Wires, hoses and duct fill in
  cabinets are the same in all of them too. Versions up to 0.1.7 refuse a
  project with a closed segment.
