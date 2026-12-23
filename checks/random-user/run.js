/* Bismillah */

/*

run.js - Ozden DB v0.4

RANDOM USER: a person who works in the grid without a plan. It plays the page of the app (ui/) in a Chrome without a
window, with real keys and a real mouse, over core/examples/bridge.rs and the test servers: cells written, pasted and
taken back, new and deleted rows, Save, pages, sorting, conditions, tabs, another session that writes meanwhile, a
network that is slow, fails, or loses the answer of a Save. After every act three things must be one: what model.js
says, what the screen shows, and what the table holds (read past the page). The same seed plays the same acts.

    cargo build -p ozden-db-core --example bridge
    node checks/random-user/run.js                          # 20 seeds of 150 acts on the three kinds
    node checks/random-user/run.js --kind sqlite --seeds 7 --steps 200 --verbose

--kind mysql|postgres|sqlite, --seeds 1-40 (or 7, or 7,12,30-35), --steps, --verbose (every act), --picture <folder> (a
picture of the page where it failed). puppeteer-core: PUPPETEER_CORE=<its folder>, or the one beside js-components.

Started Date: December 2026
Webpage: https://bug7a.github.io/

Licensed under the Apache License, Version 2.0
SPDX-License-Identifier: Apache-2.0

*/

"use strict";

const fs = require("fs");
const net = require("net");
const os = require("os");
const path = require("path");
const { spawn } = require("child_process");
const { PAGE_SIZE } = require("./model.js");
const { User, Failure, KINDS } = require("./user.js");
const { play } = require("./acts.js");

const ROOT = path.resolve(__dirname, "../..");
const BRIDGE = path.join(ROOT, "target/debug/examples", process.platform == "win32" ? "bridge.exe" : "bridge");
const CHROME = process.env.CHROME_PATH || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const PUPPETEER_PLACES = [process.env.PUPPETEER_CORE, "puppeteer-core", path.resolve(ROOT, "../../__video/node_modules/puppeteer-core")];

const loadPuppeteer = function () {
    for (const place of PUPPETEER_PLACES.filter(Boolean)) {
        try {
            return require(place);
        } catch (error) {
            // WHY no error yet: the next place may have it
        }
    }
    throw new Error("puppeteer-core is not found: PUPPETEER_CORE=<its folder>");
};

const findFreePort = function () {
    return new Promise(function (resolve) {
        const listener = net.createServer().listen(0, "127.0.0.1", function () {
            const port = listener.address().port;
            listener.close(function () { resolve(port); });
        });
    });
};

const startBridge = async function () {
    if (!fs.existsSync(BRIDGE)) throw new Error("Build the bridge first: cargo build -p ozden-db-core --example bridge");
    const port = await findFreePort();
    const child = spawn(BRIDGE, [String(port), String(PAGE_SIZE)], { stdio: ["ignore", "pipe", "inherit"] });
    await new Promise(function (resolve) { child.stdout.once("data", resolve); });
    const ended = new Promise(function (resolve) { child.once("exit", resolve); });
    return { port: port, stop: function () { child.kill(); return ended; } };
};

// The SQLite files of this run that are left
const removeFiles = function () {
    const mine = "ozden-db-random-user-" + process.pid + "-";
    fs.readdirSync(os.tmpdir()).filter(function (name) { return name.startsWith(mine); }).forEach(function (name) {
        fs.rmSync(path.join(os.tmpdir(), name), { force: true });
    });
};

// "7,30-32" → [7, 30, 31, 32]
const readSeeds = function (text) {
    const seeds = text.split(",").flatMap(function (part) {
        const [first, last = first] = part.split("-").map(Number);
        return Array.from({ length: last - first + 1 }, function (item, index) { return first + index; });
    });
    if (!seeds.length || seeds.some(isNaN)) throw new Error("--seeds " + text + " names no seed");
    return seeds;
};

const readOptions = function () {
    const args = process.argv.slice(2);
    const valueOf = function (name, other) {
        const index = args.indexOf("--" + name);
        return (index == -1) ? other : args[index + 1];
    };
    return {
        kinds: valueOf("kind", "") ? [valueOf("kind", "")] : Object.keys(KINDS),
        seeds: readSeeds(valueOf("seeds", "1-20")),
        steps: Number(valueOf("steps", 150)),
        verbose: args.includes("--verbose"),
        pictures: valueOf("picture", ""),
        shownSteps: Number(valueOf("show", 12)),
    };
};

// The answer: "" when every act ended well, else what went wrong
const playSeed = async function (browser, port, kind, seed, options, stats) {
    const context = await browser.createBrowserContext();
    const page = await context.newPage();
    await page.setViewport({ width: 1400, height: 900 });
    await page.emulateMediaFeatures([{ name: "prefers-reduced-motion", value: "reduce" }]);
    const user = new User(kind, seed, page, port, options);
    let fault = "";
    try {
        await user.prepare();
        await user.openApp();
        await play(user, options.steps);
    } catch (error) {
        fault = (error instanceof Failure) ? error.message : error.stack;
        if (options.pictures) await page.screenshot({ path: path.join(options.pictures, kind + "-" + seed + ".png") }).catch(function () {});
    }
    await user.close().catch(function () {});
    await context.close();
    Object.keys(user.stats).forEach(function (name) { stats[name] = (stats[name] || 0) + user.stats[name]; });
    if (!fault) return "";
    return fault + "\n" + user.steps.slice(-options.shownSteps).map(function (step, index, shown) {
        return "      " + (user.steps.length - shown.length + index + 1) + ". " + step;
    }).join("\n");
};

const main = async function () {
    const options = readOptions();
    const bridge = await startBridge();
    const browser = await loadPuppeteer().launch({
        headless: "new",
        executablePath: CHROME,
        args: ["--no-sandbox", "--disable-background-timer-throttling", "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows"],
    });
    let failed = 0;
    const stats = {};
    try {
        for (const kind of options.kinds) {
            for (const seed of options.seeds) {
                const fault = await playSeed(browser, bridge.port, kind, seed, options, stats);
                if (fault) failed++;
                if (fault) console.log("FAIL " + kind + " seed " + seed + ": " + fault);
            }
        }
    } finally {
        await browser.close();
        await bridge.stop();
        // WHY here too: Windows does not delete the file of a seed while the bridge has it open
        removeFiles();
    }
    const acts = Object.keys(stats).sort().map(function (name) { return name + " " + stats[name]; }).join(", ");
    console.log("Acts: " + acts);
    console.log(failed ? "RANDOM USER: " + failed + " FAILED" : "RANDOM USER: ALL PASS");
    process.exit(failed ? 1 : 0);
};

main().catch(function (error) {
    console.error(error);
    process.exit(1);
});
