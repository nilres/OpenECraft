- **Symbols that travel with a part:** a part takes copies of the project symbols it names along when it is transferred to
  the parts database, uploaded to the parts server or exported as JSON (*Symbols in the JSON export* switches that off), or
  on request in the *Functions* tab, which shows what each copy was made from and when. A project without the symbol gets
  the copy with the part; one with another drawing under the same key keeps its own and gets the copy under a new key,
  unless the user chooses the project's symbol or replaces it. Commands: `copy_part_symbols`, `use_part_symbols` and
  `clash` of `save_project_part` (#1370).
