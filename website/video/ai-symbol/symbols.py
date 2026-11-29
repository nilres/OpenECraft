"""The symbols of the video "ai-symbol": the BODAS controller RC27-18/40 of Bosch Rexroth
(material number R917013301) as seven function blocks of one device.

The pins and their functions are those of the connection diagram and the overview of
functions of the data sheet RE 95208/2026-11-05 (pages 13 to 23). `definitions()` gives
the symbol definitions as `merge_symbol_definitions` of the MCP server takes them;
`python symbols.py` prints the pins of each block and checks that every pin of the two
connectors (A01 to A60, K01 to K94) is used exactly once.
"""

import json
import sys

LIBRARY = "Bosch Rexroth"
TYPE = "RC27-18/40"
PITCH = 4  # the grid of the connection points in mm
STUB = 4  # from a connection point to the outline
SMALL = 1.8

# Pins without a function at this type: K27 / K28 are the Ethernet of RC27-18E/40.
UNUSED = ["K26", "K27", "K28", "K48", "K49", "K50"]


def rows(text, *pins):
    return [(pin, text) for pin in pins]


# Each block: key, name, function, the pins of its left and of its right side from the
# top, each with the text beside it; None leaves a row free between two groups.
BLOCKS = [
    ("supply", "Supply, sensor supplies, CAN", "main", 64,
     rows("T30 +UB", "K01", "K03", "K05", "A45", "A60") + [None]
     + rows("T15 ignition", "K24") + [None]
     + rows("T31 GND", "K02", "K04", "K06", "A15", "A30") + [None]
     + rows("Inhibit 1 (high = run)", "K22") + rows("Inhibit 2 (low = run)", "K21"),
     rows("VSS_1 5 V", "K71", "K72") + rows("VSS_2 5 V", "K93", "K94") + rows("VSS_3 5 V", "K70")
     + rows("VSS_4 10 V", "K20") + [None]
     + rows("Signal GND", "K18", "K19", "K23", "K46", "K47", "K79") + [None]
     + [("K88", "CAN_1 H"), ("K66", "CAN_1 L"), ("K89", "CAN_2 H"), ("K67", "CAN_2 L"),
        ("K90", "CAN_3 H (ISOBUS)"), ("K68", "CAN_3 L (ISOBUS)"), ("K91", "CAN_4 H"), ("K69", "CAN_4 L"),
        ("K92", "LIN")]),
    ("inputs_1", "Inputs 1: input devices 1 and 2", "aux", 64,
     rows("DI / U / R", "K43") + rows("DI / U / I / R", "K38", "K39", "K40", "K41", "K42")
     + rows("DI / U / R / f / SENT", "K52", "K53", "K59", "K60") + rows("DI / U / I / f / DSM", "K54", "K55"),
     rows("DI / U / AO 0-10 V", "K62") + rows("DI / U / I / R", "K44", "K45", "K63", "K64", "K65")
     + rows("DI / U / R / f / SENT", "K36", "K56", "K57", "K58") + rows("DI / U / I / f / DSM", "K37", "K61")),
    ("inputs_2", "Inputs 2: input device 3, discrete", "aux", 64,
     rows("DI / U / R", "K32", "K33") + rows("DI / U / I / R", "A36", "A37", "A38", "A39")
     + rows("DI / U / R / f", "A21", "A22", "A23", "A24") + rows("DI / U / I / f / DSM", "A43", "K30")
     + [("A44", "Inductive f, b"), ("A59", "Inductive f, a")],
     rows("DI / U 0-32 V, pull-up", "K10", "K31", "K34", "K74", "K75", "K76", "K77", "K78")
     + rows("DI / U 0-32 V", "A13", "A25", "A26", "A27", "A40", "A41", "A42")
     + rows("DI / U 0-5 V", "A14", "A28", "A29", "A57", "K11", "K35")),
    ("outputs_1", "Output cluster 1", "aux", 40, [],
     rows("HS 4 A current ctrl", "K07", "K08", "K09", "K29", "K73") + rows("HS 3 A current ctrl", "K17")
     + rows("HS 5 A switch", "A58") + [None]
     + rows("LS 4 A current ctrl", "K14", "K15", "K16") + rows("LS 4 A PWM", "K12", "K51")
     + rows("LS 4 A switch", "K13") + rows("LS 3 A switch", "A11", "A56")),
    ("outputs_2", "Output cluster 2", "aux", 40, [],
     rows("HS 3 A current ctrl", "A31", "A32", "A33", "A46", "A47", "A48") + rows("HS 5 A switch", "A49") + [None]
     + rows("LS 3 A current ctrl", "A05", "A19", "A20") + rows("LS 3 A PWM", "A03", "A18")
     + rows("LS 3 A switch", "A04", "A01", "A55")),
    ("outputs_3", "Output cluster 3", "aux", 40, [],
     rows("HS 3 A current ctrl", "A34", "A35", "A51", "A52", "A53", "A54") + rows("HS 5 A switch", "A50") + [None]
     + rows("LS 3 A current ctrl", "A02", "A09", "A17") + rows("LS 3 A PWM", "A07", "A08")
     + rows("LS 3 A switch", "A10", "A06", "A16")),
    ("outputs_lp", "Low-power outputs", "aux", 40, [],
     rows("LS 200 mA PWM", "K80", "K81", "K82", "K83") + rows("LS 200 mA switch", "K84", "K85", "K86", "K87") + [None]
     + rows("PWM / analog out", "A12", "K25")),
]

LEGEND = "DI digital, U voltage, I 4-20 mA, R resistance, f frequency"


def key(block):
    return "user:rc27_18_40_" + block


def p(x, y):
    return {"x": x, "y": y}


def line(x0, y0, x1, y1, dashed=False):
    return {"Line": {"a": p(x0, y0), "b": p(x1, y1), "dashed": dashed}}


def text(x, y, value, size=SMALL, anchor="Left"):
    return {"Text": {"pos": p(x, y), "text": value, "size": size, "anchor": anchor}}


def definition(block, name, func, width, left, right):
    """A box with the connection points of `left` and `right` on its sides."""
    count = max(len(left), len(right))
    x0, x1 = STUB, STUB + width
    top, bottom = -14, PITCH * (count - 1) + 4
    notes = []
    if block == "supply":
        notes = ["Not used: " + " ".join(UNUSED)]
    elif block.startswith("inputs"):
        notes = [LEGEND]
    elif block.startswith("outputs_") and block != "outputs_lp":
        notes = ["HS high side, LS low side"]
    bottom += 4 * len(notes)
    prims = [
        {"Poly": {"pts": [p(x0, top), p(x1, top), p(x1, bottom), p(x0, bottom)], "closed": True, "fill": False}},
        text(x0 + 2, top + 3.5, TYPE, 2.5),
        text(x0 + 2, top + 7.5, name),
        line(x0, top + 10, x1, top + 10),
    ]
    pins = []
    for side, x, edge, anchor in ((left, 0, x0, "Left"), (right, x1 + STUB, x1, "Right")):
        for i, row in enumerate(side):
            y = PITCH * i
            if row is None:
                continue
            pin, function = row
            prims.append(line(x, y, edge, y))
            prims.append(text(edge + (1.5 if anchor == "Left" else -1.5), y, function, SMALL, anchor))
            # The designation of the pin over its line, wherever the box is tall or wide.
            prims.append({"Field": {"kind": {"Pin": len(pins)}, "pos": p((x + edge) / 2, y - 1.3), "size": SMALL, "anchor": "Center"}})
            pins.append({"pos": p(x, y), "label": pin})
    for i, note in enumerate(notes):
        prims.append(text(x0 + 2, bottom - 4 * (len(notes) - i) + 1.5, note))
    return {
        "key": key(block),
        "name": f"{TYPE} {name}",
        "library": LIBRARY,
        "letter": "A",
        "func": {"Main": {"mirror": False}} if func == "main" else "Auxiliary",
        "domain": "Electrical",
        "default_label": "",
        "auto_number": False,
        "show_tag": True,
        "show_pin_labels": False,
        "prims": prims,
        "pins": pins,
        "bridges": [],
    }


def definitions():
    return [definition(*block) for block in BLOCKS]


def pins_of(block):
    return [row[0] for side in block[4:6] for row in side if row]


def main():
    used = [pin for block in BLOCKS for pin in pins_of(block)] + UNUSED
    every = [f"A{n:02}" for n in range(1, 61)] + [f"K{n:02}" for n in range(1, 95)]
    twice = sorted({pin for pin in used if used.count(pin) > 1})
    missing = sorted(set(every) - set(used))
    unknown = sorted(set(used) - set(every))
    for block in BLOCKS:
        print(f"{key(block[0])}: {len(pins_of(block))} pins")
    print(f"{len(used) - len(UNUSED)} connection points, {len(UNUSED)} pins not used, {len(every)} pins of the connectors")
    if twice or missing or unknown:
        sys.exit(f"twice: {twice}, missing: {missing}, unknown: {unknown}")
    if len(sys.argv) > 1:
        with open(sys.argv[1], "w", encoding="utf-8", newline="\n") as f:
            json.dump({"items": definitions()}, f, indent=1)


if __name__ == "__main__":
    main()
