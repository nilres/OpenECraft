- **PLC safety channels, supply points and tag adoption (F10.2):** the fail-safe points of a
  card that share a channel designation are a safety channel pair; `set_plc_point active` marks
  its active point, `get_plc_points` lists `fail_safe` and `active`, and the check of terminal
  strips and PLC addresses reports a pair without an active point or with several. A supply
  point without a channel designation lists the channel of the nearest I/O point of its card
  above it. A PLC point placed in a device box takes its card, else the card of the PLC symbol
  in the search direction.
