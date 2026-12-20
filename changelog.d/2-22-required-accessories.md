- **Required accessories (roadmap 2.22):** the parts editor marks an accessory a part does
  not work without as *Required*. Selecting such a part for a device, or putting it in place
  of another part, adds its required accessories to it, unless the new setting `project.skip_required_accessories` is on. The
  command `add_accessories` adds those a device still lacks, and the check
  `required_accessories` reports a device without one.
