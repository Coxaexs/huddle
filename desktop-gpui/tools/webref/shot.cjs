// usage: node shot.cjs <out.png> [path] [js to run before the shot]
// env PRE=<js run first>, UI=simple|advanced overrides the session's uiMode.
// The web app from the local test copy (127.0.0.1:18756), 1180x760 @2x, Turkish, as the QA Tester.
const fs = require("fs");
const { chromium } = require(process.env.HOME + "/.cache/hoffle-guide/node_modules/playwright-core");
(async () => {
  const [out, path = "/hangout", js = ""] = process.argv.slice(2);
  const token = fs.readFileSync(process.env.QA_TOKEN_FILE || (__dirname + "/../qa-token"), "utf8").trim();
  const browser = await chromium.launch({ channel: "chrome", headless: true, args: ["--hide-scrollbars"] });
  const ctx = await browser.newContext({ viewport: { width: 1180, height: 760 }, deviceScaleFactor: 2, locale: "tr-TR" });
  await ctx.addCookies([{ name: "hoffle_session", value: token, url: "http://127.0.0.1:18756" }]);
  const page = await ctx.newPage();
  if (process.env.UI) {
    await page.route("**/api/auth/session", async (route) => {
      const res = await route.fetch(); const j = await res.json();
      if (j.user) j.user.uiMode = process.env.UI;
      await route.fulfill({ response: res, json: j });
    });
  }
  await page.addInitScript(() => { try { localStorage.setItem("hoffle-locale", "tr"); } catch {} });
  await page.goto("http://127.0.0.1:18756" + path, { waitUntil: "networkidle", timeout: 60000 }).catch(() => null);
  await page.waitForTimeout(3000);
  await page.getByText("Şimdilik geç", { exact: true }).click({ timeout: 1500 }).catch(() => null);
  await page.waitForTimeout(300);
  if (process.env.PRE) await (new Function("page", `return (async () => { ${process.env.PRE} })()`))(page);
  if (js) console.log(JSON.stringify(await (new Function("page", `return (async () => { ${js} })()`))(page)));
  await page.screenshot({ path: out });
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
