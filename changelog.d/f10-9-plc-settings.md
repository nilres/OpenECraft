- **PLC settings of the project:** *Settings › PLC* holds the general PLC settings: target tracking of symbolic
  addresses with its fallback, and the address scheme new stations get (`project.plc_scheme`). Target tracking now
  tells sensors from actuators: an input takes the sensor, switch or contact on its connection, an output the
  actuator, lamp or coil. `project.plc_targets_alike` takes the first device of either kind, as before.
