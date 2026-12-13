// Drives the running app (WebView2 started with --remote-debugging-port=9222) and captures screenshots.
// Usage: node tests/visual/shoot.mjs <step> [...args]
import { chromium } from "@playwright/test";
import { mkdirSync } from "node:fs";

const [step, ...args] = process.argv.slice(2);
const out = "tests/visual/screens";
mkdirSync(out, { recursive: true });

const browser = await chromium.connectOverCDP("http://127.0.0.1:9222");
const page = browser.contexts()[0].pages().find((p) => p.url().includes("localhost:1420"));
if (!page) throw new Error("app page not found");
const invoke = (cmd, payload) => page.evaluate(([c, p]) => window.__TAURI_INTERNALS__.invoke(c, p), [cmd, payload]);
const nav = async (label) => {
  await page.getByRole("button", { name: label, exact: false }).first().click();
  await page.waitForTimeout(700);
};
const theme = async (t) => {
  await page.getByRole("button", { name: `${t} theme` }).click();
  await page.waitForTimeout(400);
};
const shot = (name) => page.screenshot({ path: `${out}/${name}.png` });

switch (step) {
  case "import": {
    const r = await invoke("import_demos", { paths: args });
    console.log(JSON.stringify(r.map((m) => [m.map, m.score_ct, m.score_t, m.id.slice(0, 8)])));
    await page.reload();
    await page.waitForTimeout(1500);
    break;
  }
  case "all": {
    for (const t of ["dark", "light"]) {
      await theme(t);
      for (const [label, name] of [
        ["Home", "home"],
        ["Matches", "matches"],
        ["Clip Library", "clips"],
        ["Editor", "editor"],
        ["Queue", "queue"],
        ["Integrations", "integrations"],
        ["Settings", "settings"],
      ]) {
        await nav(label);
        await page.waitForTimeout(600);
        await shot(`${name}-${t}`);
      }
    }
    await theme("dark");
    await nav("Home");
    break;
  }
  case "shot":
    await shot(args[0]);
    break;
  case "eval":
    console.log(JSON.stringify(await page.evaluate(args[0])));
    break;
  case "invoke":
    console.log(JSON.stringify(await invoke(args[0], JSON.parse(args[1] ?? "{}"))));
    break;
  case "radio":
    await page.getByRole("radio", { name: new RegExp(args[0]) }).click();
    await page.waitForTimeout(900);
    if (args[1]) await shot(args[1]);
    break;
  case "click":
    await page.getByText(args[0], { exact: false }).first().click();
    await page.waitForTimeout(800);
    if (args[1]) await shot(args[1]);
    break;
}
await browser.close();
