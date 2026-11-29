// Short "One search box": the command search of the title bar. "beside" is typed, Enter
// runs "Page beside the 3D view", and the cabinet stands beside the page. Three views
// of the window: as it opens, with the search open, and after the command; the search
// stays in the picture as it was when Enter was pressed.

// The search box of the title bar.
const BOX = [890, 12];
// The page pane and what the command puts into it.
const PANE = [255, 190, 700, 455];

export const start = "idle";
export const before = ["idle"];
export const views = {
    idle: async () => {},
    ask: async api => { await api.tap(...BOX, 200); await api.sleep(700); },
    done: async api => { await api.press("Enter"); await api.sleep(2200); },
};
export const PARTS = {
    box: { view: "idle", from: [770, 1, 236, 23], to: [130, 400, 820, 80] },
    search: { view: "ask", from: [315, 78, 560, 172], to: [40, 496, 1000, 307] },
    page: { view: "idle", from: PANE, to: [40, 819, 1000, 650] },
    // Lies over the page once the command has run.
    beside: { view: "done", from: PANE, to: [40, 819, 1000, 650] },
};
export const FOOTER = [1555, "openecraft.org"];
export const CAPTIONS = {
    hook: ["Hundreds of commands.", "One search box."],
    type: ["Type what you want.", "Press Enter."],
    done: ["The cabinet in 3D,", "beside the page."],
    all: ["Every command,", "plugins included."],
    end: ["Free. Open source.", "Runs in your browser."],
};

// The demo project is open: its power supply page, whole.
export async function prepare({ click, sleep }) {
    await click(100, 278, 250);
    await sleep(900);
    // A page is drawn whole only from its second visit.
    await click(100, 312, 250);
    await sleep(700);
    await click(100, 278, 250);
    await sleep(800);
    await click(211, 37, 250);
    await sleep(500);
    await click(34, 75, 250);
    await sleep(900);
    await click(69, 37, 250);
    await sleep(500);
}

// A check run writes a picture of the window after each step.
const look = ({ mode, shot }, name) => mode === "check" ? shot("short-search-" + name) : null;

export async function play(api) {
    const { say, show, type, glide, pull, sleep } = api;
    await say("hook", async () => {
        await glide(600, 400, 500);
        await glide(BOX[0] + 30, BOX[1] + 6, 900);
    });
    await say("type", async () => {
        await show("ask");
        await look(api, "1");
        await type("beside", 110);
        await look(api, "2");
        await sleep(300);
    });
    await say("done", async () => {
        await show("done");
        await look(api, "3");
        await pull(800, 480, 840, 474, 1300);
    });
    await say("all", async () => {
        await pull(840, 474, 800, 480, 1500);
    });
    await say("end", async () => {
        await glide(760, 500, 900);
    });
}
