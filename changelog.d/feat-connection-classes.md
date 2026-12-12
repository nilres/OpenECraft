- **Connection classes:** wires that are electrically separate but follow one standard
  (control 24 V, safety, analog signals …) share a connection class with a colour, a
  cross-section and a wire type. *Connections › Connection classes* lists the classes
  with their number of wires; a wire or a connection definition point picks its class in
  the properties. A wire takes the values of its class unless they are set on it or on its
  connection definition point, and before those of its potential and of the project, so
  changing the class changes all its wires; the class never joins their nets. Removing a
  class gives its wires the values of their potential back. From the command line:
  `list_connection_classes`, `set_connection_class`, `remove_connection_class` and
  `class` of `update_wire` and `add_connection_definition`
  ([#643](https://github.com/nilres/OpenECraft/issues/643)).
