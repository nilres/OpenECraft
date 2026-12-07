- **Settings levels:** a setting now comes from the program default, the company, the
  workstation, the user or the project, and the most specific level wins. The first one
  is the warning per line for moved devices (*Settings › Wire crossings*): it shows the level its
  value comes from, *Reset to level above* removes the project's value and *Use as my
  default* keeps it as the default for every project on this computer that has no value
  of its own. Commands: `list_settings`,
  `get_setting`, `set_setting`, `reset_setting` and `set_setting_level`; the company file
  is named by `OPENECRAFT_COMPANY_SETTINGS`. Projects saved before keep their warning
  setting ([#600](https://github.com/nilres/OpenECraft/issues/600)).
