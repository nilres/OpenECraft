// The video "ai-symbol": an AI agent makes the symbol of a real part, the BODAS
// controller RC27-18/40 of Bosch Rexroth, from the link to its product page. Its steps,
// for record.mjs; its texts are ai-symbol.json.
//
// The first half is the session of the agent, replayed by ai-symbol/replay.html over
// the editor: the tool calls of ai-symbol/session/transcript.json, which
// `python ai-symbol/session.py` writes (the calls Claude made over the MCP server, sent
// to it once more). The second half opens the project of that session in the editor.
import { readFileSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const DIR = join(dirname(fileURLToPath(import.meta.url)), "ai-symbol");
const PROJECT = join(DIR, "session", "rc27_18_40.oec");
const REPLAY = "document.getElementById('replay').contentWindow.replay";

let click, move, key, type, sleep;
const tap = (x, y) => click(x, y, 220);

// "Open…" of the start page, the tab of the page, and the fourth of the user symbols
// in the Insert center (output cluster 1).
const [OPEN, PAGE_TAB, ENTRY] = [[395, 307], [227, 159], [1150, 353]];
// The pixel of a point of the page in mm, when the page is fitted into its pane.
const [X0, Y0, MM] = [278.7, 211.0, 1.5725];
const P = (x, y) => [X0 + x * MM, Y0 + y * MM];
// A close look: so many steps of Ctrl and the wheel at NEAR make the page ZOOM times as
// large, with the first block (24 to 96 mm wide, from 30 mm down) in the middle of the pane.
const [NEAR, STEPS, ZOOM] = [[295, 273], 28, 4.04];
const N = (x, y) => [NEAR[0] + (P(x, y)[0] - NEAR[0]) * ZOOM, NEAR[1] + (P(x, y)[1] - NEAR[1]) * ZOOM];
// The way down the block to its CAN buses, in mm.
const DOWN = 28;

// Before the camera starts: the replay covers the editor, and the browser hands the
// file dialog of File > Open to this script.
export async function prepare({ js, call }) {
    const html = readFileSync(join(DIR, "replay.html"), "utf8");
    const transcript = readFileSync(join(DIR, "session", "transcript.json"), "utf8");
    const page = readFileSync(join(DIR, "session", "page.svg"), "utf8");
    await js(`(() => {
        const f = document.createElement('iframe');
        f.id = 'replay';
        f.style.cssText = 'position:fixed;left:0;top:0;width:100vw;height:100vh;border:0;z-index:100000;transition:opacity .7s';
        document.body.append(f);
        f.srcdoc = ${JSON.stringify(html)};
        return new Promise(ok => f.onload = () => ok(1));
    })()`);
    await js(`${REPLAY}.load(${transcript}, ${JSON.stringify(page)})`);
    await call("Page.setInterceptFileChooserDialog", { enabled: true });
}

export async function play(api) {
    ({ click, move, key, type, sleep } = api);
    const { say, js, call, zoomAt, drag, shot, frame, mode, lengths } = api;
    const check = async name => { if (mode === "check") { await sleep(600); await shot("check-" + name); } };

    // The session: each step of the replay lasts as long as its text.
    // (Its first three steps are slides: what the video shows, what an MCP server is and
    // how an assistant is connected to the one of OpenECraft.)
    for (const step of ["intro", "mcp", "connect", "prompt", "datasheet", "plan", "define", "place"]) {
        await say(step, () => js(`${REPLAY}.run(${JSON.stringify(step)}, ${Math.max(2, lengths[step] - 1.6)})`));
        await check(step);
    }
    await js("document.getElementById('replay').style.opacity = 0");
    await sleep(800);
    await js("document.getElementById('replay').remove()");

    await say("open", async () => {
        await click(...OPEN, 700);
        await sleep(400);
        // The browser would ask for the file now: it gets the project of the session.
        const { root } = await call("DOM.getDocument", { depth: 1 });
        const { nodeId } = await call("DOM.querySelector", { nodeId: root.nodeId, selector: "#rfd-input" });
        if (!nodeId) throw new Error("File > Open did not ask for a file");
        await call("DOM.setFileInputFiles", { files: [PROJECT], nodeId });
        await sleep(1500);
        await tap(...PAGE_TAB);
        await sleep(500);
        await move(...P(200, 150), 600);
        await key("f");
    });
    await check("open");
    await say("page", async () => {
        // Over the seven blocks, then near to the first.
        for (const [x, y] of [[60, 60], [152, 60], [148, 160], [244, 70], [316, 70], [316, 170], [376, 70]]) await move(...P(x, y), 260);
        await zoomAt(...NEAR, STEPS);
        if (mode === "check") { await check("near"); frame("check-near"); }
    });
    await say("pins", async () => {
        // The pointer at what is said: terminal 30, ignition, ground, the sensor supplies
        // and the signal grounds; then the page moves up to the CAN buses.
        // (A pointer over the page costs the editor a picture at every step: short ways.)
        await move(...N(26, 46), 300);
        await sleep(400);
        await move(...N(26, 70), 220);
        await sleep(250);
        await move(...N(26, 86), 200);
        await sleep(250);
        await move(...N(94, 54), 350);
        await sleep(300);
        await drag(...N(94, 82), ...N(94, 82 - DOWN), "right", 450);
        await move(...N(94, 112 - DOWN), 250);
        await sleep(2200);
    });
    await check("can");
    await say("insert", async () => {
        await drag(...N(94, 82 - DOWN), ...N(94, 82), "right", 350);
        await zoomAt(...NEAR, -STEPS);
        await move(...ENTRY, 450);
        await sleep(500);
        await click(...ENTRY, 200);
        await move(...P(92, 196), 500);
        if (mode === "check") await check("symbol");
        await sleep(1800);
        await key("Escape");
    });
    await check("insert");
    await say("outro", async () => {
        await sleep(600);
        await click(...P(60, 60), 800);
        await sleep(2500);
        await move(...P(210, 215), 1500);
    });
    await check("end");
}
