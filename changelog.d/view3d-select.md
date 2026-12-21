- **Selecting in large 3D panel layouts (roadmap 1.18):** clicking a device in the 3D view
  of a large layout highlights it at once instead of rebuilding the whole view, which took
  seconds with thousands of devices. Devices of the same model are sent to the graphics
  card once and drawn many times, so the view needs about half the memory there.
