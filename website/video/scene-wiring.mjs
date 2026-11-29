// Short "Wire the cabinet with a checklist": the Wiring workspace of the demo project.
// The checklist names the wires, the 3D view shows the route of the one picked; three
// wires are ticked off, and the progress counts them and their metres. One view of the
// window, shown as four parts: the wire picked, the cabinet, the progress and the list.

// The arrow that minimises the ribbon, the workspace menu of the title bar with its
// entry "Wiring" and the arrow that folds the card of the wire picked.
const [RIBBON, WORKSPACES, WIRING, FOLD] = [[1262, 37], [340, 12], [308, 90], [1246, 114]];
// The first row of the list: its box and its name.
const [BOX, NAME] = [[26, 398], [170, 392]];

export const start = "window";
export const before = ["window"];
export const views = { window: async () => {} };
export const PARTS = {
    wire: { view: "window", from: [356, 87, 500, 55], to: [40, 400, 1000, 110] },
    cabinet: { view: "window", from: [350, 262, 640, 400], to: [40, 522, 1000, 625] },
    progress: { view: "window", from: [0, 146, 352, 58], to: [140, 1159, 800, 132] },
    list: { view: "window", from: [0, 368, 352, 118], to: [40, 1303, 1000, 335] },
};
export const FOOTER = [1715, "openecraft.org"];
export const CAPTIONS = {
    hook: ["Wire the cabinet", "with a checklist."],
    route: ["Each wire: its route,", "colour and length."],
    tick: ["Done? Tick it off.", "Pick the next one."],
    again: ["Its route lights up", "in the cabinet."],
    count: ["It counts the wires", "and the metres."],
    end: ["Free. Open source.", "Runs in your browser."],
};
// The progress: the wires and the metres.
export const MARKS = { count: { part: "progress", row: [1, 56] } };

// The demo project is open: the Wiring workspace without the ribbon, the card of the
// wire folded, so that the cabinet has room.
export async function prepare({ click, sleep }) {
    await click(...RIBBON, 250);
    await sleep(900);
    await click(...WORKSPACES, 250);
    await sleep(600);
    await click(...WIRING, 250);
    await sleep(7000);
    await click(...FOLD, 250);
    await sleep(2500);
}

// A check run writes a picture of the window after each step.
const look = ({ mode, shot }, name) => mode === "check" ? shot("short-wiring-" + name) : null;

export async function play(api) {
    const { say, tap, glide, sleep } = api;
    // Ticks the first wire off and picks the next one.
    const next = async () => {
        await tap(...BOX, 350);
        await sleep(350);
        await tap(...NAME, 300);
        await glide(NAME[0] + 90, NAME[1] + 40, 300);
    };
    await say("hook", async () => {
        await glide(640, 480, 900);
    });
    await say("route", async () => {
        await glide(NAME[0] + 60, NAME[1] + 12, 900);
        await look(api, "1");
    });
    await say("tick", async () => {
        await next();
        await look(api, "2");
    });
    await say("again", async () => {
        await next();
        await look(api, "3");
    });
    await say("count", async () => {
        await next();
        await glide(250, 430, 500);
        await look(api, "4");
    });
    await say("end", async () => {
        await glide(640, 500, 900);
    });
}
