# Editing speed

The speed budgets that the benchmark gate of the merge train enforces and how the canvas meets them.

| Budget (benchmark at 500, 2,000 and 5,000 pages; 2,000 is the typical size) | Target |
| --- | --- |
| Frame while panning or dragging; own edit visible | < 16 ms |
| Visible page and open reports up to date | < 100 ms |
| Open a project / switch page | < 1 s / < 50 ms |
| Page with 100,000 entities / 3D enclosure with 2,000 parts | 60 fps |
| Hit test or snap | < 1 ms |
| Edit affecting 10,000 block properties: visible page up to date (`block values` in the speed benchmark) | < 100 ms |
| Edit on a 2,000-page project: visible page and its checks up to date (a full analysis took 6.1 to 6.3 s on 2026-12-03 in the generated benchmark of 1.1, and 0.15 s at 1,000 and 0.83 s at 5,000 pages in the upstream `scale` example, the reference by decision [0.12](../roadmap/decisions.md#d-0-12), whose projects the benchmark builds since 2026-12-25: there the full analysis took 1.2 s at 500 pages; [storage.md](storage.md#speed-of-the-storage-layer)) | < 100 ms |

Analysis is the largest cost: a full analysis grows faster than the project (4 times the pages took about 10 times
as long), so incremental analysis (2.4) and analysis on worker threads (1.3, on the jobs of 2.5) come before any
other speed work. Checks and reports that still read the whole project are converted in order of their measured
cost, the most expensive first; until then they run as a background job after an edit, not on the UI thread.

**How the budgets are held.** The 500-page benchmark runs on every push (`bench` in `ci.yml`) and in the merge
train's gates; the 2,000- and 5,000-page ones run nightly (`bench.yml`) and report their times against the budgets
above in the summary of the run. The limits (`limit_ms` in `crates/openecraft-analysis/benches/speed.rs`) start at the
time measured on CI plus half (a case not timed there yet keeps a wide margin) and are lowered as work lands (a
ratchet), never raised to make a change pass; the edit benchmark goes through the operations and their change sets and
includes the checks, as an edit in the editor does. Memory is measured beside time: on tablets and phones memory, not time, is the limit, and
pages on demand (3.3, 3.27) keep only the engineering content and the shown pages in memory.

The benchmark projects are those of the upstream `scale` example (`sample::scale_project`: the demo's
schematic pages copied, device tags of their own). Potentials and interruption points keep their names in every
copy, so a few connections run through all pages (1,485 wires on 495 pages at 500 pages). On them, measured on
2026-12-25 at 500 pages (Windows, i7-12700, release), these are over their limits: the full checks (554 s; the
`readability` check alone 444 s), the own edit (1.2 s, 1.7 s on a page with a cable), the edit frame with the
analysis on the worker (1.6 s) and inline (717 s, it runs the checks), and the open and save of the project folder
(2.2 to 2.7 s, 1.2 s). Their limits stay; these are the next speed work of 1.1.

How the canvas meets them, as in a CAD program:

- A retained GPU scene with instanced symbols and a glyph atlas, so a frame redraws only what changed.
- An R-tree per page for selection and object snaps: endpoint, midpoint, intersection, perpendicular, tangent and
  centre.
- Window and crossing selection, grips and dynamic input; a keyboard command line with aliases beside the ribbon.
- In 3D: picking through a bounding volume tree, culling, level of detail, instancing, section views and mates.
