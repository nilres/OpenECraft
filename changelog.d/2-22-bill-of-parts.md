- **Bill of parts (roadmap 2.22):** the bill of materials takes the parts of the devices
  from the new query `bill_of_parts`, one row per part reference with its device by id
  and the components of an assembly below it, now at any depth. The new check
  `assembly_cycle` reports a part that contains itself through its assemblies.
