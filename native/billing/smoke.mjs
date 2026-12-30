// Opens the built Windows app and takes one typed order to payment and one spoken order.
// node smoke.mjs <bolpos-billing.exe> <screenshot.png>   (needs playwright-core)
import {execFileSync, spawn} from "node:child_process";
import {existsSync} from "node:fs";
import path from "node:path";
import {chromium} from "playwright-core";

const [exe, shot] = process.argv.slice(2);
const said = path.resolve("crates/voice/test/order.wav"); // "table 4 par do masala chai aur ek paneer tikka", a computer voice
const app = spawn(path.resolve(exe), {stdio: "inherit", env: {...process.env, BOLPOS_TEST_VOICE: said}});
let page;
try {
  let browser;
  for (let i = 0; !browser; i++) {
    if (app.exitCode !== null) throw new Error(`The app closed by itself with code ${app.exitCode}`);
    try { browser = await chromium.connectOverCDP("http://127.0.0.1:9222"); } catch (e) { if (i > 30) throw e; await new Promise(r => setTimeout(r, 1000)); }
  }
  page = browser.contexts()[0].pages()[0] ?? await browser.contexts()[0].waitForEvent("page");
  page.setDefaultTimeout(20000);
  await page.getByLabel("Type an order").fill("टेबल 4 पर दो मसाला चाय, 1 sandwich aur 1 paneer tikka");
  await page.getByRole("button", {name: "Add", exact: true}).click();
  await page.locator(".total", {hasText: "₹389"}).waitFor();
  await page.getByRole("button", {name: "Cash", exact: true}).click();
  await page.getByRole("button", {name: "Received"}).click();
  await page.getByText("Paid by Cash. Thank you!").waitFor();
  await page.getByRole("button", {name: "Done"}).click();

  // The same table again, by voice: download the voice pack, then speak.
  await page.getByRole("button", {name: "Speak an order"}).click();
  await page.getByRole("button", {name: "Download"}).click();
  await page.getByText("Voice is ready").waitFor({timeout: 300000});
  await page.getByRole("button", {name: "Speak an order"}).click();
  await page.getByText("T4: 2 × Masala Chai, 1 × Paneer Tikka").waitFor({timeout: 60000});
  await page.locator(".total", {hasText: "₹294"}).waitFor();
  await page.screenshot({path: shot});
  const db = path.join(process.env.APPDATA, "in.bolpos.billing", "bolpos.db");
  if (!existsSync(db)) throw new Error("No database at " + db);
  console.log("Typed order paid and saved, spoken order understood");
} catch (e) {
  // Show what was really on the screen: the page if we reached it, otherwise the whole desktop.
  if (page) await page.screenshot({path: shot}).catch(() => {});
  else console.log(execFileSync("powershell", ["-NoProfile", "-Command", `
    Get-CimInstance Win32_Process -Filter "Name like 'bolpos%' or Name like 'msedgewebview2%'" | Format-List Name, ProcessId, CommandLine | Out-String -Width 4000
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    [System.Drawing.Graphics]::FromImage($i).CopyFromScreen(0, 0, 0, 0, $i.Size)
    $i.Save('${path.resolve(shot)}')`], {encoding: "utf8"}));
  throw e;
} finally {
  app.kill();
}
process.exit(0);
