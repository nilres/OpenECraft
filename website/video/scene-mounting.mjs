// Short "The workshop drawing is already done": the control cabinet of the demo project
// in 3D above, the mounting layout page the editor generates of it below. Two views:
// the Panel layout workspace with the 3D view and the Schematic workspace with the page.

// The workspace menu of the title bar and its entries.
const [WORKSPACES, SCHEMATIC, PANEL] = [[340, 12], [316, 40], [324, 65]];

export const start = "cabinet";
// The page comes into the picture when it is spoken of.
export const before = ["cabinet"];
export const views = {
    page: async api => { await api.tap(...WORKSPACES, 250); await api.tap(...SCHEMATIC, 200); await api.sleep(1000); },
    cabinet: async api => { await api.tap(...WORKSPACES, 250); await api.tap(...PANEL, 200); await api.sleep(2500); },
};
export const PARTS = {
    cabinet: { from: [222, 240, 664, 384], to: [40, 400, 1000, 578] },
    page: { from: [305, 255, 580, 385], to: [40, 996, 1000, 664] },
};
export const FOOTER = [1735, "openecraft.org"];
export const CAPTIONS = {
    hook: ["You build the", "cabinet in 3D."],
    page: ["The workshop drawing", "is already done."],
    what: ["Mounting plate and door,", "to scale."],
    end: ["Free. Open source.", "Runs in your browser."],
};

// The demo project is open: its cabinet in 3D, fitted, then its mounting layout page,
// near: the mounting plate and the door.
export async function prepare({ click, drag, sleep }) {
    await click(...WORKSPACES, 250);
    await click(...PANEL, 250);
    await sleep(3500);
    // The Messages pane of this workspace makes room for the cabinet.
    await click(1000, 598, 250);
    await click(1034, 648, 250);
    await sleep(700);
    await click(858, 75, 250);
    await click(863, 137, 250);
    await sleep(10000);
    await click(858, 75, 250);
    await click(848, 281, 250);
    await sleep(2500);
    await click(...WORKSPACES, 250);
    await click(...SCHEMATIC, 250);
    await sleep(2500);
    await click(100, 442, 250);
    await sleep(900);
    // A page is drawn whole only from its second visit.
    await click(100, 416, 250);
    await sleep(700);
    await click(100, 442, 250);
    await sleep(800);
    await click(211, 37, 250);
    await sleep(400);
    await click(34, 75, 250);
    await sleep(900);
    for (let i = 0; i < 4; i++) { await click(110, 87, 250); await sleep(450); }
    await drag(400, 350, 528, 424, "right", 900);
    await sleep(600);
}

// A check run writes a picture of the window after each step.
const look = ({ mode, shot }, name) => mode === "check" ? shot("short-mounting-" + name) : null;

export async function play(api) {
    const { say, show, glide, pull, sleep } = api;
    await say("hook", async () => {
        await pull(520, 430, 600, 420, 1400);
        await look(api, "1");
    });
    await say("page", async () => {
        await show("page");
        await glide(500, 400, 700);
        await look(api, "2");
    });
    await say("what", async () => {
        await glide(520, 520, 1200);
        await sleep(300);
        await glide(740, 430, 1500);
    });
    await say("end", async () => {
        await glide(700, 500, 900);
    });
}
