- **Bus ports on any device (roadmap 2.30):** a drive, valve terminal or converter that is no PLC station joins a bus
  system through ports of its own, with designation, kind and address. The PLC pane lists them and shows the devices in
  the topology; the commands `set_bus_port` and `remove_bus_port` edit them, and `connect_ports` takes `device:port`.
  The PLC hardware check covers these devices as it does stations.
