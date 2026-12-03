# Circuit simulation

Run the circuits of a project: operate push buttons and switches, watch relays, lamps, motors, the PLC and cylinders react, and read voltages and currents.

## What is simulated

The simulation takes the circuit from the schematic as it is drawn: the connections,
the functions of the devices and the data of their parts. Nothing has to be prepared.

- **Sources**: potentials with a voltage (`+24V`, `L1` to `L3`, `N`), power supplies
  and transformers feed their circuits. Direct, single-phase and three-phase circuits
  are calculated; every potential has its voltage and every device its current and
  power.
- **Switching devices**: push buttons, switches, emergency stops, sensors and
  protective devices are operated by hand; relays and contactors pick up and drop out
  after their times, and on-delay and off-delay contacts follow after the time of the
  part.
- **Loads**: lamps light, motors run and show whether they turn forward or in
  reverse, valve coils switch. Diodes and LEDs conduct in one direction only.
- **PLC**: the inputs and outputs of the PLC are part of the circuit, and a program
  in Structured Text runs between them ([the PLC and its program](#the-plc-and-its-program)).
- **Motions**: the cylinders of the fluid plan and the motions of the project move
  and actuate their position switches ([motions](#motions-cylinders-and-plant-parts)).

Values the project has no data for, such as the power of a lamp without a part, are
assumed and listed in the report *Simulation: assumed values*.

## The Simulation workspace

*Tools › Simulation* opens the workspace and **F5** runs and ends the simulation.
While it runs the page shows the circuit in colours:

| Colour | Meaning |
| --- | --- |
| Red | Live: a source reaches the wire |
| Blue | Return path |
| Grey | Dead: no source reaches the wire |
| Orange | Working: a lamp that is lit, a motor that runs, a coil that is on |
| Green | Actuated: a contact with the path it closes, a cylinder that left its start |
| Magenta | A device with a fault |

- A click on a push button presses it for a moment, **Shift+click** keeps it pressed.
  A click on a switch, a protective device or a sensor changes it over.
- *Pause* holds the time, *Single step* lets 10 ms pass and *Reset* starts from rest.
  *Simulation speed* slows the time down to 1/100, to watch a relay pick up.
- The pane *Simulation control* lists the devices with their state, voltage and
  current, the motions and the scenarios of the project.
- The pages cannot be edited while the simulation runs: end it with F5, change the
  circuit and run it again. A project changed by a command starts at rest again.

## Voltages, currents and the timing diagram

The pointer over a wire or a symbol reads the voltage, the current and the power
there, like a measuring instrument. Beads run along the wires in the direction of the
current.

The pane *Timing diagram* draws the states of the devices, the inputs and outputs of
the PLC and the way of the motions over the time. **Alt+click** on a wire or a symbol
adds its voltage or current as a probe, a second Alt+click takes it away.

*Export* saves the page or all pages in the simulated state (SVG, PDF), the timing
diagram (SVG) and the recorded values (CSV).

## Scenarios

A scenario is a list of steps that operate devices, let time pass and say what is
expected. A project keeps its scenarios; they are written and played in the pane
*Simulation control*, and the project check plays every one of them and reports what
it did not expect. A circuit that is changed later is tested again with every check.

```text
press -S3; wait 0.2; release -S3
wait 0.3
expect -K1 on; expect -M1 forward; expect -P1 works
expect -K1 current > 0.05
```

| Step | What it does |
| --- | --- |
| `press -S1`, `release -S1` | Presses and releases a push button |
| `set -S1 on`, `set -S1 off` | Puts a switch, a protective device or a sensor |
| `wait 0.5`, `wait 200ms` | Lets time pass |
| `expect -K1 on`, `off`, `works`, `idle` | The state of a device, or whether a load works |
| `expect -M1 forward`, `reverse` | The direction a motor turns in |
| `expect -P1 voltage > 20`, `current < 1`, `power > 2` | A voltage (V), current (A) or power (W) |
| `set Reset on`, `set Level 40`, `free Reset` | Sets a variable of the PLC by hand and lets it go again |
| `expect Fault on`, `expect Count = 3` | A variable of the PLC |
| `fault -M1 short`, `open`, `earth`, `repair -M1` | Puts a fault into a device and takes it out |
| `set -MM1 100`, `expect -MM1 on`, `expect Part > 50` | Puts a motion (percent of its way) and expects where it is |

Steps are separated by `;` or line breaks; a line that begins with `#` is a comment.

## The PLC and its program

The inputs of the PLC read the voltages of the circuit and its outputs feed it. The
pane *PLC program* holds a program in **Structured Text** (IEC 61131-3) and its cycle
time; the program names the inputs and outputs by their symbolic name or their
address.

```text
VAR
    Eject : TP;
    Stuck : TON;
END_VAR
Eject(IN := Part_present AND Motor_running, PT := T#300ms);
Valve := Eject.Q;
Stuck(IN := Part_present, PT := T#2s);
IF Stuck.Q THEN
    Fault := TRUE;
ELSIF Reset THEN
    Fault := FALSE;
END_IF;
```

- The language has assignments, `IF`, `CASE`, `FOR`, `WHILE` and `REPEAT`, the timers
  `TON`, `TOF` and `TP`, the counters `CTU` and `CTD`, the edges `R_TRIG` and
  `F_TRIG` and the flip-flops `SR` and `RS`.
- While the simulation runs the pane lists the inputs, outputs and variables with
  their values. A value is set by hand there, and a click on an input or output on
  the page sets it too; the next click lets it go.
- Without a program the outputs are what is set by hand.
- The project check reports a program that cannot be read, with its line.

## Protective devices and faults

A circuit breaker, a fuse or a motor protection switch with a part trips as its
characteristic says: it carries an overload for a time and opens a short circuit at
once. The short-circuit current of the supply point
([electrical calculations](calculations.md#electrical-calculations-and-verification))
limits what the mains deliver.

A fault is put into a device with the right mouse button in the pane *Simulation
control*, or by a step of a scenario: a **short circuit**, an **interruption** or an
**earth fault**. The page shows the device in magenta, and the editor tells which
protective device tripped at which current.

## Motions: cylinders and plant parts

A motion is what the circuit moves. It takes its time and actuates position switches
on a part of its way.

- **Cylinders** of the [fluid plan](fluid-and-process.md#fluid-power) move by
  themselves: a cylinder extends while the coil of its valve is on and goes back by
  its spring or by the second coil. The position switches linked to the cylinder are
  actuated at the ends of its way.
- **Motions of the project** describe the rest of the plant: a slide, a part on a
  conveyor, a level. *Simulation control › Motions › New motion* takes the devices
  that move it forward and back (a motor that turns in reverse moves it back), the
  time for the way and the position switches with the part of the way they are
  actuated on, in percent: `-BG1 95-100, -BG2 0-5`.
- The pane shows where a motion is, and its slider puts it there by hand. The timing
  diagram draws its way, and the pointer over a cylinder reads its position.

## Reports, checks and the command line

- Reports: *Simulation: voltages and currents* (the circuit at rest and after each
  scenario), *Simulation: scenarios* and *Simulation: assumed values*.
- Checks: *Simulation scenarios*, *PLC program of the simulation* and *Motions of the
  simulation* are part of the [project check](reports-and-checks.md#project-check).
- The [command line and the MCP server](../command-line.md) simulate without a
  window: `simulate` plays steps or a scenario and answers with the state of the
  circuit, `simulation_step` goes on step by step. `set_simulation_scenario`,
  `set_plc_program` and `set_simulation_motion` write what the project keeps.
- [Plugins](../plugins.md#rust-plugins) add device models that tell the simulation
  what a symbol is in the circuit.

```bash
openecraft-cli -p conveyor.oec simulate --steps "press -S3; wait 0.5; expect -M1 forward"
openecraft-cli -p conveyor.oec simulate --scenario "Part ejected"
openecraft-cli -p conveyor.oec export --format simulation_timing --options "scenario=Part ejected" --path timing.svg
```

## Examples and limits

The example *4 · Conveyor with PLC and control cabinet* has scenarios, a PLC program
and a part that travels on the conveyor; *5 · Electro-pneumatic press* moves its
cylinders by their valves.

The simulation calculates steady states between switching events. It leaves out
what happens while a contact bounces or a motor starts, the voltage drop of the
wires, and pressures and flows in hoses and pipes. It supports the planning and does
not replace the test of the plant.
