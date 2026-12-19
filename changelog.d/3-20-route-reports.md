- **Report definitions over routes, bundles, field cables and the bonding:** a report definition
  can have them as its rows (`"root": "route"`, `"bundle"`, `"field_cable"`, `"bonding"`); they
  give the rows of the routing and bundle lists, the field cable routing and the equipotential
  bonding (roadmap 3.20).
- **Route reports keep their table:** the routing and bundle lists run from definitions and are
  computed again only when the 3D routing or the project they read changes.
