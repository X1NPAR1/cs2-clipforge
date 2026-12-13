// Captures the README screenshots from the running app (CDP on :9222) into docs/screenshots.
import { chromium } from "@playwright/test";
const out = "docs/screenshots";
const b = await chromium.connectOverCDP("http://127.0.0.1:9222");
const page = b.contexts()[0].pages().find((p) => p.url().includes("localhost:1420"));
const I = (c, p) => page.evaluate(([c, p]) => window.__TAURI_INTERNALS__.invoke(c, p), [c, p]);
const wait = (ms) => page.waitForTimeout(ms);
const settings = async (patch) => {
  const s = await I("get_settings");
  await I("save_settings", { settings: patch(s) });
  await page.reload();
  await wait(1800);
};
const nav = async (label) => {
  await page.getByRole("button", { name: label }).first().click();
  await wait(900);
};
const shot = (n) => page.screenshot({ path: `${out}/${n}.png` });
const mirage = async () => {
  await page.getByText("Team HeavyGod vs", { exact: false }).first().click();
  await wait(1500);
};

await settings((s) => ({ ...s, language: "en", theme: "dark", plan: { ...s.plan, mode: "multi_kills" } }));
await nav("Home");
await mirage();
await shot("home-dark");
await settings((s) => ({ ...s, plan: { ...s.plan, mode: "match_recap" } }));
await mirage();
await page.getByText("Clip Plan").first().scrollIntoViewIfNeeded();
await wait(600);
await shot("recap-dark");
await settings((s) => ({ ...s, plan: { ...s.plan, mode: "multi_kills" } }));
await nav("Matches");
await mirage();
await shot("matches-dark");
await page.getByRole("tab", { name: "Detailed stats" }).click();
await wait(1200);
await shot("stats-dark");
await nav("Clip Library");
await wait(800);
await shot("clips-dark");
await nav("Editor");
await page.evaluate(() => [...document.querySelectorAll("button")].filter((b) => /fame|HeavyGod/.test(b.textContent)).slice(0, 4).forEach((b) => b.click()));
await wait(500);
await page.getByRole("button", { name: "Frag movie preset" }).click();
await wait(800);
await shot("montage-dark");
await nav("Settings");
await shot("settings-dark");
await settings((s) => ({ ...s, theme: "light" }));
await nav("Home");
await mirage();
await shot("home-light");
await settings((s) => ({ ...s, theme: "dark", language: "tr" }));
await nav("Ana Sayfa");
await mirage();
await shot("home-tr");
await b.close();
