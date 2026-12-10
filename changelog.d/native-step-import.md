### Fixed

- Read part STEP models with Monstertruck's native STEP reader, including elliptical and polyline edges rejected by the cadmpeg bridge. Keep the existing cadmpeg reader for representation maps. Preserve assembly placements, length units and excluded keep-out products, and refuse incomplete native conversions instead of silently dropping faces. IGES keeps its existing reader. Native STEP imports retain surface RGB colours in the part mesh and preview.
