- **General routing rules (roadmap 2.27):** a routing rule can apply to a potential, a class,
  all cables or all wires instead of one wire, for example "potential 24V avoids duct A" or
  "all cables through the path at the cable entry". It also holds for what is added later. The
  order of the list still decides: where two rules disagree, the higher one wins, general or
  not. Cables follow such rules in the 3D routing. Wires and cables with control points, or
  that follow another route, are left as they are, and so are frozen routes. The check
  *Routing rules* names what a rule could not be followed for, once for each reason.
  `add_route_rule` and `edit_route_rule` take `potential`, `class` or `all`.
