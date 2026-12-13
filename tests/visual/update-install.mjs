import { chromium } from "@playwright/test";
const browser = await chromium.connectOverCDP("http://127.0.0.1:9223");
const page = browser.contexts()[0].pages()[0];
await page.getByRole("button", { name: /Install and restart|Kur ve yeniden başlat/ }).click();
for (let i = 0; i < 20; i++) {
  await page.waitForTimeout(1500);
  const t = await page.locator("body").innerText().catch(() => null);
  if (t === null) { console.log("window closed (installer running)"); break; }
  const l = t.split("\n").filter((x) => /indir|download|kur|install|%/i.test(x)).slice(-3);
  console.log(i, JSON.stringify(l));
}
await browser.close().catch(() => {});
