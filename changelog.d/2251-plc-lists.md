- **PLC assignment lists (F10.7):** *Import symbol table* in the PLC pane now compares a list changed in the PLC tool (CSV
  or STEP 7 SDF) with the project and shows the old and new values of every point before anything changes. Rows are
  matched by address or by name, for all stations or one. Names are taken over as symbolic addresses, addresses can be
  moved by name, and points the list lacks are listed and stay. Scripts use `import_into` with the merger `plc_list`.
