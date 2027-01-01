// Opens the built Windows app and takes one typed order to payment, one spoken order, one through Partner to the token display, an expense told by staff, and goods without a bill.
// node smoke.mjs <bolpos-billing.exe> <screenshot.png>   (needs playwright-core)
import {execFileSync, spawn} from "node:child_process";
import {copyFileSync, existsSync, writeFileSync} from "node:fs";
import os from "node:os";
import path from "node:path";
import {chromium} from "playwright-core";

const [exe, shot] = process.argv.slice(2);
const said = path.join(os.tmpdir(), "said.wav"); // what the microphone "hears", changed on the way
const say = name => copyFileSync(path.resolve("crates/voice/test", name), said);
say("order.wav"); // "table 4 par do masala chai aur ek paneer tikka", a computer voice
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
  await page.locator(".total", {hasText: /₹\s389/}).waitFor();
  await page.getByRole("button", {name: "Cash", exact: true}).click();
  await page.getByRole("button", {name: "Paid, print the bill"}).click();
  await page.getByText("Paid by Cash. Thank you!").waitFor();
  await page.getByRole("button", {name: "Done"}).click();

  // Partner with the real Windows mouse, in a window and in full screen: menu, a dish, Next, then + three times quickly.
  {
    await page.getByRole("button", {name: "More", exact: true}).click();
    await page.getByRole("button", {name: "Settings"}).click();
    await page.getByRole("button", {name: /Second screens/}).click();
    const opening = browser.contexts()[0].waitForEvent("page");
    await page.getByRole("button", {name: "Open Partner"}).click();
    const p = await opening;
    p.setDefaultTimeout(15000);
    const press = async (what, times = 1) => {
      await what.waitFor();
      await p.waitForTimeout(400);
      const b = await what.boundingBox(), dpr = await p.evaluate(() => devicePixelRatio);
      execFileSync("powershell", ["-NoProfile", "-File", path.resolve("billing/mouse.ps1"), "BolPOS Partner", Math.round((b.x + b.width / 2) * dpr), Math.round((b.y + b.height / 2) * dpr), times], {stdio: "inherit"});
    };
    for (const full of [false, true]) {
      if (full) { await p.evaluate(() => window.__TAURI__.core.invoke("full_screen")); await p.waitForTimeout(1500); }
      await press(p.getByRole("button", {name: "मेन्यू से चुनिए"}));
      await press(p.getByRole("button", {name: /Samosa/}));
      await press(p.getByRole("button", {name: "आगे (1)"}));
      await press(p.getByRole("button", {name: "More Samosa"}), 3);
      await p.locator(".cart b", {hasText: "4"}).waitFor();
      await press(p.getByRole("button", {name: "रद्द कीजिए"}));
      await p.getByText("बोलिए “Hey Partner”").waitFor();
      console.log(`Partner follows the real mouse ${full ? "in full screen" : "in a window"}`);
    }
    await page.evaluate(() => window.__TAURI__.core.invoke("close_screen", {name: "partner"}));
  }

  // The same table again, by voice: download the voice pack, then speak.
  await page.getByRole("button", {name: "Speak an order"}).click();
  await page.getByRole("button", {name: "Download"}).click();
  await page.getByText("Voice is ready").waitFor({timeout: 300000});
  await page.getByRole("button", {name: "Speak an order"}).click();
  await page.getByText("2 Masala Chai, 1 Paneer Tikka for Table 4").waitFor({timeout: 60000});
  await page.locator(".total", {hasText: /₹\s294/}).waitFor();
  await page.getByRole("button", {name: "Undo"}).click();
  await page.locator(".total", {hasText: /₹\s0/}).waitFor();

  // The app learns a voice: "Hey Partner, safai wale ko sadhe teen sau rupaye diye", three times.
  await page.getByRole("button", {name: "More", exact: true}).click();
  await page.getByRole("button", {name: "Staff", exact: true}).click();
  await page.getByRole("button", {name: "+ Staff member"}).click();
  await page.getByLabel("Name").fill("Ramesh");
  await page.getByRole("button", {name: "Save", exact: true}).click();
  await page.getByRole("button", {name: "Teach voice"}).click();
  say("expense.wav");
  for (const n of [1, 2, 3]) await page.getByRole("button", {name: `Say sentence ${n}`}).click({timeout: 60000});
  await page.getByText("BolPOS knows this voice").waitFor({timeout: 60000});
  await page.getByRole("button", {name: "Billing", exact: true}).click();

  // A customer at Partner: "Hey Partner, do samose aur ek masala chai dena", cash, then the token.
  await page.getByRole("button", {name: "More", exact: true}).click();
  await page.getByRole("button", {name: "Settings"}).click();
  await page.getByRole("button", {name: /Second screens/}).click();
  const opened = browser.contexts()[0].waitForEvent("page");
  await page.getByRole("button", {name: "Open Partner"}).click();
  const partner = await opened;
  partner.setDefaultTimeout(60000);
  say("partner.wav");
  await partner.getByText("क्या यह सही है?").waitFor();
  const quiet = Buffer.alloc(16044); // half a second of nothing
  quiet.write("RIFF", 0); quiet.writeUInt32LE(16036, 4); quiet.write("WAVEfmt ", 8); quiet.writeUInt32LE(16, 16); quiet.writeUInt16LE(1, 20); quiet.writeUInt16LE(1, 22);
  quiet.writeUInt32LE(16000, 24); quiet.writeUInt32LE(32000, 28); quiet.writeUInt16LE(2, 32); quiet.writeUInt16LE(16, 34); quiet.write("data", 36); quiet.writeUInt32LE(16000, 40);
  writeFileSync(said, quiet);
  // The recording may just have been opened once more. Let that pass, or it counts as a further order.
  await partner.waitForTimeout(12000);
  await partner.getByText("Samosa").waitFor();
  await partner.getByRole("button", {name: "कैश", exact: true}).click();
  await partner.getByText("काउंटर पर कैश दीजिए").waitFor();
  await page.getByRole("button", {name: "Paid in Cash"}).click();
  await page.getByText("TOKEN P1").waitFor();
  await partner.locator(".token", {hasText: "P1"}).waitFor();
  await page.getByRole("button", {name: "Done"}).click();
  await page.getByRole("button", {name: "More", exact: true}).click();
  await page.getByRole("button", {name: "Settings"}).click();
  await page.getByRole("button", {name: /Second screens/}).click();
  const board = browser.contexts()[0].waitForEvent("page");
  await page.getByRole("button", {name: "Open Token display"}).click();
  await (await board).getByText("P1", {exact: true}).waitFor({timeout: 60000});
  await partner.screenshot({path: shot});
  // The same voice tells the main app about money it spent.
  await page.getByRole("button", {name: "Billing", exact: true}).click();
  say("expense.wav");
  await page.getByRole("button", {name: "Speak an order"}).click();
  await page.getByText("Is this right?").waitFor({timeout: 60000});
  writeFileSync(said, quiet);
  if (await page.getByLabel("Cash paid ₹").inputValue() !== "350") throw new Error("The amount was not understood");
  if (await page.getByLabel("Said by").locator("option:checked").textContent() !== "Ramesh") throw new Error("The voice was not known");
  await page.getByRole("button", {name: "Yes, save"}).click();
  await page.getByText(/₹\s350 saved/).first().waitFor();
  // Goods without a bill, typed, with a photo, and approved.
  await page.getByLabel("Type an order").fill("10 kg pyaaz aaya hai");
  await page.getByRole("button", {name: "Add", exact: true}).click();
  await page.getByLabel("Said by").selectOption({label: "Ramesh"});
  await page.locator("#b_file").setInputFiles(path.resolve("billing/src-tauri/icons/icon.png"));
  await page.getByAltText("The photo you added").waitFor();
  await page.getByLabel(/There is no bill/).check();
  await page.getByRole("button", {name: "Send to the owner"}).click();
  await page.getByRole("button", {name: "More", exact: true}).click();
  await page.getByRole("button", {name: "Stock", exact: true}).click();
  await page.getByRole("button", {name: "Owner: look"}).click();
  await page.getByAltText("The photo that was added").waitFor();
  await page.getByRole("button", {name: "Approve"}).click();
  await page.getByRole("status").filter({hasText: "Onion 10 kg received. In stock now"}).waitFor();
  await page.getByRole("button", {name: "More", exact: true}).click();
  await page.getByRole("button", {name: "Report", exact: true}).click();
  await page.getByText(/, Cash, Ramesh/).waitFor();
  const db = path.join(process.env.APPDATA, "in.bolpos.billing", "bolpos.db");
  if (!existsSync(db)) throw new Error("No database at " + db);
  console.log("Typed order paid and saved, spoken order understood, Partner gave a token, the token display shows it, an expense was saved for the voice that told it, goods without a bill were approved");
} catch (e) {
  // Show what was really on the screen: the page if we reached it, otherwise the whole desktop.
  const last = page?.context().pages().at(-1);
  if (last) await last.screenshot({path: shot}).catch(() => {});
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
