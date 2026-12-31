/**
 * Puts the pictures of the apps into phones, a tablet and a TV for the README.
 * This isn't a test: someone has to look at what comes out.
 */
import { readFileSync } from "node:fs";
import { test, type Page } from "@playwright/test";

const shot = (device: string, name: string) =>
  `data:image/png;base64,${readFileSync(`pictures/apps/for the README, ${device}/porchside/porchside/pictures/${name}.png`).toString("base64")}`;

async function put(page: Page, name: string, content: string) {
  await page.setContent(`<style>
    body { margin: 0; background: none }
    #all { display: flex; align-items: center; width: max-content }
    img { display: block; box-sizing: border-box; object-fit: cover; object-position: top }
    .phone { width: 370px; height: 804px; border-radius: 46px; border: 9px solid #1c2623 }
    .phone[alt="Android phone"] { border-radius: 18px }
    .tablet { width: 1600px; border-radius: 52px; border: 26px solid #1c2623 }
    .tv { width: 1600px; border-radius: 12px; border: 12px solid #1c2623 }
    .foot { width: 420px; height: 12px; margin: 34px auto 0; border-radius: 6px; background: #1c2623 }
    .foot::before { content: ""; display: block; width: 150px; height: 34px; margin: 0 auto; translate: 0 -34px; background: #1c2623 }
  </style><div id="all">${content}</div>`);
  await page.waitForFunction(() => [...document.images].every((image) => image.complete));
  await page.locator("#all").screenshot({ path: `pictures/done-${name}.png`, omitBackground: true });
}

test("the apps get their frames", async ({ browser }) => {
  const page = await (await browser.newContext({ viewport: { width: 1700, height: 1400 }, deviceScaleFactor: 1 })).newPage();
  const phones = [["iPhone", "devices"], ["Android phone", "movies"], ["iPhone", "files"], ["Android phone", "terminal"]];
  await put(page, "apps-phones", phones.map(([device, name]) => `<img class="phone" alt="${device}" src="${shot(device, name)}" style="margin-left:${device === phones[0][0] && name === phones[0][1] ? 0 : 36}px">`).join(""));
  await put(page, "apps-tablet", `<img class="tablet" src="${shot("iPad", "screen")}">`);
  for (const [device, name] of [["Apple TV", "movies"], ["Android TV", "devices"]]) {
    await put(page, `apps-${device.toLowerCase().replace(" ", "-")}`, `<div><img class="tv" src="${shot(device, name)}"><div class="foot"></div></div>`);
  }
});
