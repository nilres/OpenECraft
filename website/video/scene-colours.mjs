// Short "Every wire in its colour": the power supply page of the demo project, its
// wires all drawn alike; a click on View > Wire colours draws each in the colour of
// its potential. One view of the window, shown as two parts: the button and the page.

// The switch "Wire colours" of the View tab.
const COLOURS = [620, 109];

export const start = "window";
export const before = ["window"];
export const views = { window: async () => {} };
export const PARTS = {
    button: { view: "window", from: [566, 97, 112, 24], to: [284, 400, 512, 110] },
    page: { view: "window", from: [245, 200, 400, 380], to: [40, 526, 1000, 950] },
};
export const FOOTER = [1560, "openecraft.org"];
export const CAPTIONS = {
    hook: ["Which wire is neutral?", "Which one is earth?"],
    click: ["One click:", "Wire colours."],
    show: ["Neutral blue, earth", "green and yellow."],
    print: ["Printed that way too:", "PDF and SVG."],
    end: ["Free. Open source.", "Runs in your browser."],
};

// The demo project is open: its power supply page, near: the supply rails and the
// main circuit below them.
export async function prepare({ click, drag, sleep }) {
    await click(100, 278, 250);
    await sleep(900);
    await click(211, 37, 250);
    await sleep(500);
    // A page is drawn whole only from its second visit.
    await click(100, 312, 250);
    await sleep(700);
    await click(100, 278, 250);
    await sleep(800);
    await click(34, 75, 250);
    await sleep(900);
    for (let i = 0; i < 4; i++) { await click(110, 87, 250); await sleep(450); }
    await drag(300, 300, 658, 549, "right", 1200);
    await sleep(600);
}

// A check run writes a picture of the window after each step.
const look = ({ mode, shot }, name) => mode === "check" ? shot("short-colours-" + name) : null;

export async function play(api) {
    const { say, tap, glide, sleep } = api;
    await say("hook", async () => {
        // Beside the circuit: a wire under the pointer lights up.
        await glide(560, 410, 800);
        await glide(590, 480, 900);
    });
    await say("click", async () => {
        await sleep(300);
        await tap(...COLOURS, 400);
        await look(api, "1");
    });
    await say("show", async () => {
        await glide(640, 110, 300);
        await sleep(600);
        await glide(570, 440, 500);
        await look(api, "2");
    });
    await say("print", async () => {
        await glide(585, 470, 600);
    });
    await say("end", async () => {
        await glide(595, 500, 900);
    });
}
