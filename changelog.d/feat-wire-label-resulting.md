- **Placed wire labels with the resulting colour and cross-section:** a `Color` label
  shows the colour the wire is made with: its own, else its potential's, else the wire
  defaults (the `resulting_color` of `get_page` and the wire list), so a wire that
  takes its colour from its potential is labelled too. The new kind `CrossSection`
  shows the resulting cross-section the same way, in the editor's placed wire labels
  and through `update_wire` `labels` (#888).
