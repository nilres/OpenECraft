# Plan F10.2: PLC I/O points and channels

Roadmap item [F10.2](../phase-4-parity/10-plc-bus.md#f10-2) (L, needs [2.30](../phase-2-object-model.md#2-30),
[2.43](../phase-2-object-model.md#2-43), [2.22](../phase-2-object-model.md#2-22),
[2.17](../phase-2-object-model.md#2-17), [2.36](../phase-2-object-model.md#2-36)): channel designation, signal type
and signal range (also from part function templates), data length, multi-function points, safety controller
channels, supply points tied to channels, point texts taken from the path, adoption of device tags, unplaced points
kept as objects. Reference rows E-10-009, E-10-011 to E-10-013, E-10-020, E-10-024, E-10-076, E-10-110, E-10-146,
E-10-155 and E-10-163 of the
[EPLAN reference](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/10-plc-bus.md),
which cite the public EPLAN help only. Issue #1784. Cited code is `master` at `15824a2d6`.

Written by Computer C.

**State:** PR 1 merged (#2067); PR 2 open. Left for a follow-up: safety pairs of channels of complete module
symbols, and signal range in the AutomationML and assignment list exports.

## Done-when

A card from a part with templates offers channels with signal ranges; a point with two functions shows both; a
safety channel pair is marked and checked; a point without a placed symbol stays in the project and shows in the
navigator.

## Where it stands

- **Point texts from the path** (E-10-011): built. `text::function_text` takes the path function text of the page
  when a point has none (`openecraft-model` `text.rs`, `path_text`); `plc::Point::function_text` reads it.
- **Channel designation** (E-10-011, E-10-110): of the symbol only. `PlcChannel::designation` of a single point
  symbol and `PlcChannelDef::designation` of a module channel; a placed single point cannot change it. The
  built-in row `plc.channel` (integer) is read by nothing.
- **Signal type, signal range, data type** (E-10-011, E-10-012): the built-in rows `plc.signal_type`,
  `plc.signal_range` and `plc.data_type` exist but `plc::Point` reads none of them; a single point's data type is
  `Bool` or the word type of its address, a module channel's may be set (`set_plc_channel data_type`). Function
  templates (`openecraft_parts::FunctionTemplate`) hold kind, connection points and description only.
- **Multi-function points** (E-10-013): a module channel without direction is listed as `IO`; there is no point
  whose signal type is set on it.
- **Unplaced points** (E-10-146, E-10-155, E-10-163): derived, not kept. `unplaced::plc_channels` lists the free
  channels of a card's device description and the missing channels of a symbol family; nothing keeps a point that
  has no symbol, and the open PLC templates of a card's part are not offered (`unplaced::device_functions` leaves
  PLC kinds out).
- **Safety channels** (E-10-020): PR 2. `plc::safety_pairs`: the fail-safe single points of a card (signal type
  `F-DI` / `F-DO` or `plc.fail_safe`) that share a channel designation; `plc.active_channel` (545) marks the active
  one; `terminal_strips_and_plc` reports a pair without an active point or with several, and `duplicate_symbols`
  counts a pair once.
- **Supply points tied to channels** (E-10-076, E-10-155): PR 2. A `power_supply` point without a channel
  designation of its own takes that of the nearest I/O point of its card above it on its page
  (`plc::supply_channels`).
- **Adoption of device tags** (E-10-024): PR 2. A single PLC point placed takes the card of its device box, then
  that of the PLC symbol in the search direction (`ops::adopted_tag`, group of PLC symbols, any letter), then the
  card placed last; a module symbol keeps a tag of its own.
- **Bus data on block properties** (E-10-009): belongs to [F10.3](../phase-4-parity/10-plc-bus.md#f10-3).

## Design

1. **Channel data are four texts**: channel designation, signal type, signal range, data type (`plc::ChannelData`).
   A single point keeps its own as built-in properties (`plc.channel_designation`, new, 539; `plc.signal_type`,
   `plc.signal_range`, `plc.data_type`). What a point lacks it takes from the point its card keeps with its
   designation (design 3), then from the function template of the card's part the point fills
   (`parts::pair_templates`, paired once per card). They are read, not copied on part selection: a changed
   part shows at once, as `function.drive_device_type` does (F10.1 PR 2).
2. **A signal type names one or two functions** (`plc_hw::signal_functions`): `DI`, `DO`, `AI`, `AO`, the safety
   `F-DI`, `F-DO`, or two joined by `/`. A point of two (`DI/DO`) is a multi-function point and is listed with the
   kind of both (E-10-013). Its direction and address stay those of its symbol, so addressing, counts and pairing
   are unchanged; making a signal type turn a point into another one is left to F10.4, which owns addressing.
3. **A card keeps points without symbol** (`PlcCard::points`, `plc_hw::CardPoint`): designation (unique on the
   card, E-10-155), channel data, address, symbolic address, comment. A kept point is unplaced while no PLC point
   of the card has its designation (`plc::unplaced_points`); placed, it stays as the data the placed point falls
   back to, and it is unplaced again when that symbol is deleted. Keyed by card and designation, so it needs no
   hidden ID: a copied card brings its points.
4. **Offered where unplaced functions are**: `unplaced::plc_channels` lists the kept points with the symbol of
   their first function (a digital input without one) and the open PLC templates of the part of a card without a
   device description, with channel and signal range. The navigator's unplaced view and the PLC view read that
   list; the PLC pane has a tab of the kept points.

## File format

New optional fields only: `PlcCard.points`, `FunctionTemplate.channel`, `signal_type`, `signal_range`,
`data_type`, and the built-in property 539. They belong to the unreleased format 2026.12.24
([versions.md](../../architecture/versions.md)); older files have none and read as before, no converter.

## Pull requests

### PR 1: Channel data, templates, multi-function and kept points (M)

- Design 1 to 4; commands `set_plc_point` with `channel`, `signal_type`, `signal_range`, `data_type`, new
  `set_plc_card_point`; `get_plc_points` with `signal_type`, `signal_range`, `placed` and the kept points;
  `set_plc_card` and `set_plc_card_point` accept a device whose part has PLC templates.
- The PLC pane's tab of the points without symbol.
- Done when: a card from a part with templates offers channels with signal ranges; a point with two functions
  shows both; a point without a placed symbol stays in the project and is listed, in tests.

### PR 2: Safety channels, supply points, tag adoption (M)

- Safety channel pairs (E-10-020): points of a safety card that share a channel designation are a pair, one of
  them active; check for a pair without an active point or with two, and for two pairs on one symbolic address.
- Supply points tied to an I/O channel (E-10-076, E-10-155): by a channel designation typed on the supply point,
  then by the nearest I/O point of the card above it on the page (the help gives no distances).
- Device tag adoption of PLC points (E-10-024): a point without its own tag takes that of the box it sits in, then
  of the point in its search direction.
- Done when: a safety channel pair is marked and checked, and a supply point lists with its channel.

## Order and risks

PR 2 needs PR 1. F10.4 (addressing) may make the signal type of a single-function point set its direction.

- A template pairs with a point of its kind (`plc_in` with a PLC input template): a point whose symbol has
  another direction than its template gets no data from it.
- AutomationML and the assignment list exports do not write signal range yet.
- Safety pairs are built from single points only: a channel of a complete module symbol has no active flag yet.
