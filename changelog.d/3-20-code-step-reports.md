- **The calculations and diagrams of the built-in reports as code steps:** every built-in report runs
  from a report definition now (roadmap 3.20). The reports that formats do not give (short circuit,
  cable diagram, climate and others) are code steps by their names, listed by `list_report_steps`,
  which a definition of the project can name: `{"name": "our_climate", "code": "climate"}`. A
  definition with a code step and no columns lists no objects and is computed again only when what
  its step reads changes.
