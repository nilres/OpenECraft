- **Jumpers as links (roadmap 2.21):** a jumper of a terminal strip is now stored as links
  between the terminals it joins instead of a number on each terminal designation. It
  stays on its terminals when they are renumbered, relabelled or moved, and deleting a
  terminal in the middle of a jumper joins its neighbours again in the same undo step.
  Jumper numbers are counted 1 … n in strip order. New checks report a jumper that ends
  at a terminal not on the strip, links that run in a circle and a terminal that does
  not take the jumper's kind. Older projects are converted when opened.
