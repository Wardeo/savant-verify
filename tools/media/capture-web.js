// Record the live browser app replaying the demos (no key needed).
// Writes screenshots and one screen recording per scene into OUT_DIR.
//   node capture-web.js   (inside mcr.microsoft.com/playwright, OUT_DIR=/out)
const { chromium } = require("playwright");
const fs = require("fs");
const path = require("path");

const SITE = process.env.SITE || "https://wardeo.github.io/savant-verify/";
const OUT = process.env.OUT_DIR || "/out";
const SIZE = { width: 1920, height: 1080 };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function scene(browser, name, steps) {
  const dir = path.join(OUT, `tmp-${name}`);
  const context = await browser.newContext({
    viewport: SIZE,
    deviceScaleFactor: 1,
    colorScheme: "dark",
    recordVideo: { dir, size: SIZE },
  });
  const page = await context.newPage();
  await page.goto(SITE, { waitUntil: "networkidle" });
  // Larger text so the video reads on a phone (CSSOM write; the site's CSP
  // forbids injected stylesheets).
  await page.evaluate(() => { document.documentElement.style.zoom = "1.6"; });
  await steps(page);
  const video = page.video();
  await context.close();
  fs.renameSync(await video.path(), path.join(OUT, `web-${name}.webm`));
  fs.rmSync(dir, { recursive: true, force: true });
  console.log(`scene ${name}: ok`);
}

async function pickDemo(page, demo) {
  await page.locator("#demo").scrollIntoViewIfNeeded();
  await sleep(800);
  await page.selectOption("#demo", demo);
  // The site's CSP forbids eval, so wait on elements rather than waitForFunction.
  await page.locator("article.item").first().waitFor({ timeout: 30000 });
  await page.getByText(/\d+ verified ·/).first().waitFor({ timeout: 30000 });
  await sleep(800);
}

async function showItem(page, idPattern, shot) {
  const item = page.locator("article.item", { hasText: idPattern }).first();
  await item.evaluate((el) => {
    // One smooth scroll to a computed offset; a second scroll call would
    // cancel the first mid-flight.
    const top = el.getBoundingClientRect().top + window.scrollY - 40;
    window.scrollTo({ top, behavior: "smooth" });
    // The site's CSP forbids injected stylesheets; CSSOM writes are allowed.
    el.style.outline = "4px solid #f5c542";
    el.style.outlineOffset = "6px";
    el.style.borderRadius = "6px";
  });
  await sleep(2200);
  if (shot) await page.screenshot({ path: path.join(OUT, `${shot}.png`) });
  await sleep(2500);
}

async function main() {
  const browser = await chromium.launch();

  await scene(browser, "transcript", async (page) => {
    await sleep(1500);
    await pickDemo(page, "transcript");
    await page.locator("#report-heading").evaluate((el) => el.scrollIntoView({ behavior: "smooth", block: "start" }));
    await sleep(2000);
    await page.screenshot({ path: path.join(OUT, "web-summary.png") });
    await sleep(1500);
    await showItem(page, "[C8]", "web-c8-contradicted");
  });

  await scene(browser, "repair", async (page) => {
    await pickDemo(page, "transcript");
    await showItem(page, "[C2]", "web-c2-repaired");
  });

  await scene(browser, "driftmax", async (page) => {
    await pickDemo(page, "drift-max");
    await page.locator("#report-heading").evaluate((el) => el.scrollIntoView({ behavior: "smooth", block: "start" }));
    await sleep(2500);
    await page.screenshot({ path: path.join(OUT, "web-driftmax-summary.png") });
    await showItem(page, "word-regexp", "web-driftmax-word-regexp");
  });

  await browser.close();
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
