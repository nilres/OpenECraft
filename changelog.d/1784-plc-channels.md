- **PLC channels (F10.2):** a PLC point has a channel designation, a signal type, a signal
  range and a data type (`set_plc_point`); a point without its own values shows those of the
  function template of its card's part, whose templates now carry them. A point of two
  functions (signal type `DI/DO`) is listed with both. A card keeps points without a placed
  symbol (`set_plc_card_point`): they are listed in `get_plc_points`, in the unplaced functions
  of the navigator and in a tab of the PLC pane until a point with their designation is placed.
  The open PLC functions of a card's part are offered there with their channel and signal range.
  The PLC tag exports write the data type chosen for an analog point.
