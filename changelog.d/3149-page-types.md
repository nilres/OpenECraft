- **Page types in the page tree and in the dialogs (#3149):** the page tree can be grouped by page type, alone or below
  the structure. The New page menu, the page properties and the page templates offer the types in alphabetical order, each
  marked interactive or automatic, with a tooltip that says what the type does; the types of the project are among them.
  A page template keeps its page type (command `set_page_template_type`), and `list_pages` says the type of each page and
  whether it is analysed.
