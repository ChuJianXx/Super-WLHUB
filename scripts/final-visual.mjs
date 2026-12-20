import { chromium } from "playwright-core";
import { mkdir } from "node:fs/promises";
import path from "node:path";
const out = path.resolve("screenshots"); await mkdir(out,{recursive:true});
const browser = await chromium.launch({ executablePath: "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe", headless: true, args:["--disable-gpu","--no-sandbox"] });
const page = await browser.newPage({ viewport:{width:1792,height:966}, deviceScaleFactor:1, locale:"zh-CN" });
const errors=[]; page.on("pageerror",e=>errors.push(e.message)); page.on("console",m=>{if(m.type()==="error")errors.push(m.text());});
await page.goto("http://127.0.0.1:1420",{waitUntil:"networkidle"}); await page.waitForTimeout(500);
await page.screenshot({path:path.join(out,"final-device.png")});
await page.locator(".receiver-user-card").scrollIntoViewIfNeeded();
await page.waitForTimeout(900);
await page.screenshot({path:path.join(out,"final-receiver.png")});
for (const [label,name,full] of [["自动切换","final-auto",true],["配置","final-profiles",true],["设置","final-settings",true],["活动","final-activity",false]]) {
  await page.locator(".main-nav .nav-item",{hasText:label}).click(); await page.waitForTimeout(650);
  await page.screenshot({path:path.join(out,name+".png"),fullPage:full});
}
console.log(JSON.stringify({errors},null,2)); await browser.close();
