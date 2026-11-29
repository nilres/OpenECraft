// Short "Dark or light": the power supply page of the demo project beside its control
// cabinet in 3D; View > Appearance > Theme turns the editor light and dark again. Two
// views of the window: as it is, and with the theme menu open; the menu stays in the
// picture as it was when the theme was picked.

// The Windows menu of the View tab with its entry "Page beside the 3D view".
const [WINDOWS, BESIDE] = [[938, 75], [988, 161]];
// The Appearance menu of the View tab, its entry "Theme" and the themes.
const [APPEARANCE, THEME, LIGHT, DARK] = [[1084, 75], [1085, 137], [1017, 161], [1017, 185]];
// The theme the menu is opened for.
let pick = LIGHT;

export const start = "window";
export const before = ["window"];
export const views = {
    // The theme the pointer is on is picked, which closes the menu.
    window: async api => { if (api.picking) { await api.tap(...pick, 100); await api.sleep(400); } },
    menu: async api => {
        api.picking = true;
        await api.tap(...APPEARANCE, 150);
        await api.sleep(150);
        await api.tap(...THEME, 120);
        await api.sleep(200);
        // The recorder moves the pointer a little once a view is in front: onto the theme.
        await api.glide(pick[0] - 3, pick[1] - 30, 150);
    },
};
export const PARTS = {
    page: { view: "window", from: [425, 212, 200, 452], to: [40, 400, 400, 904] },
    cabinet: { view: "window", from: [868, 212, 290, 452], to: [460, 400, 580, 904] },
    menu: { view: "menu", from: [990, 118, 252, 86], to: [225, 1326, 630, 215] },
};
export const FOOTER = [1630, "openecraft.org"];
export const CAPTIONS = {
    hook: ["Dark mode,", "or paper white?"],
    light: ["Pick Light: the whole", "editor follows."],
    both: ["Schematic, 3D view,", "every pane."],
    dark: ["Prefer dark?", "Pick it again."],
    end: ["Free. Open source.", "Runs in your browser."],
};

// The demo project is open: its power supply page beside the cabinet in 3D, without
// the panes at the right, as in scene-find.mjs.
export async function prepare({ click, drag, zoomAt, sleep }) {
    await click(100, 278, 250);
    await sleep(900);
    await click(211, 37, 250);
    await sleep(500);
    await click(...WINDOWS, 250);
    await sleep(600);
    await click(...BESIDE, 250);
    await sleep(3500);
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
    // The cabinet from the front (the cube of the 3D view), turned a little, with the
    // background of the view around it, which the theme changes.
    await click(1202, 242, 250);
    await sleep(2500);
    await zoomAt(1023, 440, -5);
    await sleep(800);
    await drag(1010, 640, 1017, 638, "left", 700);
    await sleep(1500);
}

// A check run writes a picture of the window after each step.
const look = ({ mode, shot }, name) => mode === "check" ? shot("short-theme-" + name) : null;

export async function play(api) {
    const { say, show, glide, sleep } = api;
    const turn = async theme => {
        pick = theme;
        await show("menu");
        await look(api, theme === LIGHT ? "menu-light" : "menu-dark");
        await sleep(350);
        await show("window");
    };
    await say("hook", async () => {
        // Beside the circuit: a symbol under the pointer gets a frame.
        await glide(497, 400, 900);
    });
    await say("light", async () => {
        await turn(LIGHT);
        await look(api, "light");
    });
    await say("both", async () => {
        await glide(497, 480, 700);
        await glide(1020, 620, 1100);
    });
    await say("dark", async () => {
        await turn(DARK);
        await look(api, "dark");
    });
    await say("end", async () => {
        await glide(1030, 630, 900);
    });
}
