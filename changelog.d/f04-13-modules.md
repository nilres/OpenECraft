- **Modules (roadmap F04.13):** a part can be assembled of parts for the devices in it, for example a motor starter
  `-A1` with the breaker `-A1-Q1` and the contactor `-A1-K1`. Placing it gives every device its part, and the bill of
  materials counts these parts once, with the module. The new check *Devices of modules* names a device of a module that
  is missing, has no part or has another one, with a quick fix. For scripts: `set_part_components`, `distribute_module`.
