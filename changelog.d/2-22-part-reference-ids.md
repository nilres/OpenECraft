- **Part references with ids (roadmap 2.22):** every part assigned to a device now has an
  id of its own and a role: the main part, a further part or an accessory of another part of
  the device. Replacing a part keeps its id and its accessories, and removing a part removes
  its accessories too. The new commands `replace_device_part` and `remove_device_part` work
  by id, and `list_devices` shows the ids and roles. A project with assigned parts is saved
  in the newest file format, so older versions ask to update OpenECraft instead of losing
  the ids.
