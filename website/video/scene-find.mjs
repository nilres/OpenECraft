// Short "Click a symbol, find the device": the power supply page of the demo project
// beside its control cabinet in 3D, in Cross-select mode. A click on the motor
// protection switch, the contactor and the terminals marks each device in the cabinet;
// a click on a PLC card in the cabinet opens its page of the schematic. One view of
// the window, shown as two parts side by side, as the window has them: the main
// circuit of the page and the mounting plate of the cabinet.

// The Windows menu of the View tab with its entries "Page beside the 3D view" and
// "Cross-select mode".
const [WINDOWS, BESIDE, CROSS] = [[938, 75], [988, 161], [972, 185]];
// On the page: the motor protection switch -Q1, the contactor -K1 and the terminals
// -X1. In the cabinet: the PLC card -A2.
const [Q1, K1, X1, A2] = [[549, 344], [549, 433], [550, 511], [1001, 438]];
// Where the pointer rests on the page: beside the circuit, on no wire (a wire under
// the pointer lights up).
const REST = [[497, 388], [497, 472]];

export const start = "window";
export const before = ["window"];
export const views = { window: async () => {} };
export const PARTS = {
    page: { view: "window", from: [425, 212, 200, 452], to: [40, 430, 426, 963] },
    cabinet: { view: "window", from: [893, 212, 260, 452], to: [486, 430, 554, 963] },
};
export const FOOTER = [1490, "openecraft.org"];
export const CAPTIONS = {
    hook: ["Click a symbol.", "Find the device."],
    more: ["Contactor, terminals:", "marked in 3D."],
    back: ["And the other", "way round:"],
    page: ["Pick the PLC.", "Its page opens."],
    end: ["Free. Open source.", "Runs in your browser."],
};

// The demo project is open: its power supply page beside the cabinet in 3D, without
// the panes at the right, the cabinet seen from the front and a little from the right.
export async function prepare({ click, drag, zoomAt, sleep }) {
    await click(100, 278, 250);
    await sleep(900);
    await click(211, 37, 250);
    await sleep(500);
    await click(...WINDOWS, 250);
    await sleep(600);
    await click(...BESIDE, 250);
    await sleep(3500);
    await click(...WINDOWS, 250);
    await sleep(600);
    await click(...CROSS, 250);
    await sleep(800);
    // The Insert center and the Properties make room.
    await click(1105, 159, 250);
    await sleep(700);
    await click(1092, 159, 250);
    await sleep(900);
    // A page is drawn whole only from its second visit.
    await click(100, 296, 250);
    await sleep(700);
    await click(100, 270, 250);
    await sleep(800);
    await click(34, 75, 250);
    await sleep(900);
    for (let i = 0; i < 4; i++) { await click(110, 87, 250); await sleep(450); }
    await drag(300, 300, 737, 391, "right", 1200);
    await sleep(500);
    // The cabinet from the front (the cube of the 3D view), turned a little.
    await click(1202, 242, 250);
    await sleep(2500);
    await zoomAt(1023, 440, 3);
    await sleep(800);
    await drag(1010, 640, 1017, 638, "left", 700);
    await sleep(1500);
}

// A check run writes a picture of the window after each step.
const look = ({ mode, shot }, name) => mode === "check" ? shot("short-find-" + name) : null;

export async function play(api) {
    const { say, tap, glide, sleep } = api;
    await say("hook", async () => {
        await glide(...REST[0], 500);
        await sleep(150);
        await tap(...Q1, 300);
        await glide(...REST[0], 400);
        await look(api, "q1");
    });
    await say("more", async () => {
        await tap(...K1, 300);
        await look(api, "k1");
        await sleep(350);
        await tap(...X1, 300);
        await glide(...REST[1], 300);
        await look(api, "x1");
    });
    await say("back", async () => {
        await glide(A2[0] + 60, A2[1] + 50, 500);
    });
    await say("page", async () => {
        await sleep(300);
        await tap(...A2, 300);
        await glide(A2[0] + 50, A2[1] + 40, 400);
        await look(api, "a2");
    });
    await say("end", async () => {
        await glide(A2[0] + 80, A2[1] + 20, 900);
    });
}
