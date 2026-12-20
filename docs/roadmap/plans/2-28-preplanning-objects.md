# Plan 2.28: Pre-planning objects, segment definitions and refinement to detail

Roadmap item [2.28](../phase-2-object-model.md#2-28) (M, needs [2.19](../phase-2-object-model.md#2-19)). Design:
[domain-model.md](../../architecture/domain-model.md#pre-planning-objects) ("Pre-planning objects", AG-10). Issue
#1199. The feature items of [F18](../phase-4-parity/18-preplanning.md) build on it and wait for 6.19 (D-R7); this item
does not.

Written by lane B.

## Done-when

A pre-planning object is refined into a detailed device and keeps its ID and data, covered by a test.

## What exists today

- `Project::preplanning` (`openecraft-model::model::preplanning`): segments (`Segment`, hidden ID, parent, name,
  description, function and location inherited down the tree) with their planned devices (`PlannedDevice`: tag, kind,
  description, power, voltage, part, page macro) and segment templates (named lists of planned devices).
- `openecraft_core::preplanning`: tree, paths, the planned power, the state of a planned device against the schematic,
  templates, CSV / Excel exchange, a check, and `generate`, which inserts the page macro of every planned device not in
  the schematic yet.
- The plugin `preplanning` (`openecraft-api::builtin::preplanning`): the report, two exporters and eight typed
  commands; the tools `import_preplanning` and `generate_preplanning_pages` of the command line; the pane
  `preplanning_ui`.
- **The gap:** a planned device has no ID, and it finds its device by the complete tag. A rename of the device turns
  it back into "planned", and `generate` then makes the device a second time. Segment IDs are not counted by
  `Project::object_ids`, so the ID counter can give one of them again after a reload.

## Design decisions

1. **Planned devices are objects with an ID.** `PlannedDevice::id` is a hidden ID from `Project::new_id`, given when
   the device is refined (files of older versions have none; a planned device that is never refined needs none).
   Segment and planned device IDs join `Project::object_ids`, so the counter never gives them again and the ID checks
   see them. A template and a template applied to a segment carry no IDs: every copy is a new object.
2. **The `refines` link is an ID on the planning object** for now: `PlannedDevice::refined` holds the ID of the
   device it was refined into (a in domain-model.md's `links` row is the planned device, b the device). It moves into
   `links` with `kind = refines` and `props {transfer, macro_key, hash}` when the link table exists; the reads go
   through `preplanning::refined_tag`, so only the model changes then.
3. **Refinement keeps the data.** The device takes the planned description and part where it has none; values set
   in the detail are never overwritten. The comparison afterwards (`refinement_diff`) is PR 3.
4. **The state follows the ID first, the tag second.** A refined planned device is found by its link (also after a
   rename); one not refined yet by its complete tag, as today, so existing projects keep their states.
5. **One command, every front end.** `refine_planned_device` (a `CtxSpec` command of the plugin `preplanning`) refines
   a planned device into an existing device; `generate` refines the devices it makes. Both run inside an edit, so
   undo takes the link and the data back with them.
6. **Segment definitions are a library kind** (`segment-definitions`, item number `segment.<n>`) with `kind`, default
   properties, nested `children` and `user_defined`, read through the library like page types (2.38). The nine
   predefined ones and their editor are F18.1.

## Pull requests

### PR 1: Planned devices with IDs and the refinement link (S)

- `PlannedDevice::id` and `refined`; segment and planned device IDs in `object_ids`.
- `preplanning::refine` and `refined_tag`; `generate` refines what it makes and no longer makes a refined device
  again; the state by ID first; templates and imports neither copy nor drop the IDs.
- The command `refine_planned_device`; `preplanning` lists `id` and `refined`.
- Docs (features page in four languages), catalog, changelog.

Done when: a planned device generated from a page macro keeps its ID, is linked to the device by ID, gives it its
description and part, and still shows as engineered after the device is renamed; the command makes one typed step
that undoes (tests in `openecraft-core` and `openecraft-api`).

### PR 2: Planning objects as rows with a level of detail (M)

- `PlannedDevice` gains `kind` (`function`, `loop`, `container`, `connection_plan`), `level` and `sort_key`; segments
  are planning objects of kind `segment` with the same columns, so the tree is one tree of objects (domain-model.md
  `planning_objects`).
- Commands `create_planning_object` (with the nested children of a definition) and `set_planning_level`; the check that
  a level is within `max_planning_level` (a setting) and that a parent is a segment or a container.
- The pane lists the kinds and levels.

Done when: a planning object of kind `function` is created below a segment at level 1, a parent that is a function
is refused, and a level above the setting is a finding, covered by tests.

### PR 3: Segment definitions and the refinement diff (M)

- The library kind `segment-definitions` (decision 6) with the definitions the segments of today's projects use;
  `create_planning_object` from a definition makes its nested children.
- The `refines` link gets `transfer`, `macro_key` and `hash`; the query `refinement_diff(object)` proposes create,
  set property and delete with conflicts where the detail value was changed by hand; `apply_refinement_update`
  applies a proposal as one step. A `refines` link to a device that is gone is a finding, not recreated.

Done when: changing the description of a refined planned device proposes the change for its device, a value changed
by hand in the device is a conflict and kept, and a deleted device is reported, covered by tests.
