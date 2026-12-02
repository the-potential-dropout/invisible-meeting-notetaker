// Renders the real UI with fictional demo data and saves README screenshots.
// Usage: npm run screenshots   (needs a dev server: npx vite --port 1421)
import puppeteer from "puppeteer-core";
import { existsSync } from "node:fs";

const BASE = process.env.DEMO_URL ?? "http://localhost:1421/scripts/screenshots/demo.html";
const OUT = new URL("../../docs/screenshots/", import.meta.url);
const browserPath = [
  process.env.BROWSER,
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
].find((p) => p && existsSync(p));

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const clickText = async (page, text) => {
  const ok = await page.evaluate((t) => {
    const el = [...document.querySelectorAll("button")].find((b) => b.textContent?.trim().includes(t));
    el?.click();
    return !!el;
  }, text);
  if (!ok) throw new Error(`button "${text}" not found`);
};

const browser = await puppeteer.launch({ executablePath: browserPath, headless: true, args: ["--hide-scrollbars"] });
const shoot = async (name, scene, { w = 1360, h = 860, hash = "", prep } = {}) => {
  const page = await browser.newPage();
  await page.setViewport({ width: w, height: h, deviceScaleFactor: 2 });
  await page.goto(`${BASE}?scene=${scene}${hash}`, { waitUntil: "networkidle0" });
  await wait(600);
  if (prep) await prep(page);
  await page.screenshot({ path: new URL(`${name}.png`, OUT).pathname.replace(/^\/([A-Za-z]:)/, "$1") });
  console.log("saved", name);
  await page.close();
};

await shoot("meeting-live", "meeting");
await shoot("summary", "summary", { prep: async (p) => { await clickText(p, "Summary"); await wait(300); } });
await shoot("search", "summary", {
  prep: async (p) => {
    await p.type('input[placeholder="Search all transcripts"]', "pilot");
    await wait(600);
  },
});
await shoot("settings-ai", "meeting", {
  prep: async (p) => {
    await p.click('button[title="Settings"]');
    await wait(300);
    await clickText(p, "AI (optional)");
    await wait(500);
    await clickText(p, "Test again");
    await wait(800);
  },
});
await shoot("settings-meetings", "summary", { prep: async (p) => { await p.click('button[title="Settings"]'); await wait(400); } });
await shoot("onboarding", "onboarding", { w: 1100, h: 860 });
await shoot("terms", "terms", { w: 1100, h: 980 });
await shoot("mini-prompt", "mini-prompt", { w: 360, h: 112, hash: "#mini" });
await shoot("mini-live", "mini-live", { w: 360, h: 260, hash: "#mini" });
await browser.close();
