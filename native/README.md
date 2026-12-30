# BolPOS native apps (Rust)

The desktop version of BolPOS, built with Rust, Tauri 2 and Leptos in the Marigold design. Billing is the first app. The web app in the repository root still works and is not changed by anything here.

| Folder | What it is |
|---|---|
| `crates/types` | Data shared by the core and the screens. Money is whole paise |
| `crates/core` | The rules and the SQLite database: orders, GST, KOT, payments, stock, typed and spoken orders. No screen code |
| `crates/voice` | Microphone and offline speech to text |
| `crates/printer` | Sends slips to a thermal printer (ESC/POS) |
| `crates/link` | The encrypted link between the billing computer and other computers on the same network |
| `crates/reader` | Reads a photo of a supplier bill with Claude (online) |
| `billing/ui` | The billing screen, in Leptos |
| `billing/src-tauri` | The app window. It passes each tap to the core |

## Run it on Linux
1. Install the [Tauri system packages](https://v2.tauri.app/start/prerequisites/) and Rust.
2. Once: `rustup target add wasm32-unknown-unknown` and `cargo install --locked trunk tauri-cli`.
3. From `native/billing/src-tauri`: `cargo tauri dev` to try it, or `cargo tauri build --bundles deb` for an installer.
4. Tests, from `native`: `cargo test`.

The speech library is downloaded from GitHub during the build. If that is not possible, put a shared build of sherpa-onnx 2.0.4 somewhere, set `SHERPA_ONNX_LIB_DIR` to it and build with `--no-default-features --features shared`.

On a Raspberry Pi use a 64-bit system and build on the Pi itself. This has not been tried yet.

## Windows
Every pull request that touches `native` builds a Windows installer. Open the run of "Windows billing app" on the Actions page and download `bolpos-billing-windows`. The version is set once, in `Cargo.toml`: raise it for every build that is handed out, because the file name (`BolPOS-Billing-0.11.0-setup.exe`) and the app both use it. Data is kept in `%APPDATA%\in.bolpos.billing\bolpos.db`. The installer is not signed, so Windows shows a warning the first time.

## What billing does
- Tables and numbered takeaways, menu by category, + and − on each line.
- GST split into CGST and SGST, menu prices with or without GST, round-off to the rupee.
- KOT holds only what changed. Plates removed after a KOT go out as CANCEL lines and stay on record.
- Cash, UPI (QR with the exact amount), card, or a split between them, each with a confirm step. Staff still check that UPI money has arrived.
- Discount in percent or rupees, taken off before GST.
- Past bills by day, with reprint (marked as a copy) and full or part refunds. A refund does not put stock back. There is no manager PIN yet.
- Menu page: add, change, switch off or remove dishes, their recipes and the other names staff say, or paste a whole menu from Excel. Open and old bills keep the names and prices they were made with.
- Khata: put a bill on a customer's name, take money back later, see the history.
- Shift: opening cash, what the drawer should hold, and the counted cash at the end.
- Stock: received, wasted and counted amounts, and a warning level for each ingredient. A new install starts with a sample menu and stock.
- Expiry dates: stock can be given a "use before" date. The batch that expires first is used first, and what is close to its date is shown on top.
- Counting the whole stock at once. The day report shows what was short or extra, in rupees when the price is known.
- Prep items such as gravy: making a batch takes its ingredients out of stock and puts the item in.
- Buy: vendors, orders with what is running low filled in, deliveries into stock, and what is owed. An order opens in WhatsApp with the text typed in, and the person sends it. Payments to vendors count as expenses of the day.
- Settings can bring in a backup from the web app: menu, recipes, stock, shop details and khata balances, but not old bills.
- Paying takes the recipe quantities out of stock and names what is running low. A dish shows "Out of stock" when open bills and stock leave too little for one more plate. Settings can turn that off. Ingredients that were never counted don't stop a dish.
- Kitchen: tickets with waiting time and a Ready button, plates to expect today (average of the same weekday in the last 4 weeks) and what to buy for them. It is a page in this app, and can also run on its own computer in the kitchen, see Other computers.
- Report by day: sales, how it was paid, GST, discounts, refunds, dishes, wastage and expenses. Cash expenses come off what the drawer should hold.
- Thermal printing on 58 mm or 80 mm paper, on an installed or network printer (Settings, Printer). Slips are sent as pictures, so Hindi prints on any ESC/POS printer. Without a printer chosen, Print opens the system print window. No real printer has been tried yet.
- Barcodes: a scanner that types like a keyboard adds a bottle or packet to the open bill, once its barcode is on the dish (Menu page). On the Stock page, Scan packs adds one pack for each scan. A new barcode is asked about once.
- Typed orders in English, Hinglish or Hindi: `table 4 do masala chai, 1 sandwich`, `parcel 2 samose`, `टेबल 4 पर दो चाय`. If one word is not understood, nothing is added.
- Spoken orders with the microphone button, see below.
- Every tap is saved at once, so open orders come back after a crash or power cut. The file is `~/.local/share/in.bolpos.billing/bolpos.db`.

## Second screens
Settings, Second screens opens and closes them. Each fills a monitor that no other BolPOS window uses, or opens in a window. F11 or Escape switches between the two. They run on the same computer as billing and close with it. For another computer see below.
- Partner, see below.
- Kiosk: the same steps as Partner, but by touching the menu, with no microphone.
- Token display: takeaways the kitchen is working on, and those ready in the last 15 minutes. It follows the Ready button on the Kitchen page.
- Customer display: the bill that is open on the billing page, the UPI QR while it is being paid, and a thank you.

## Other computers
The same app on another computer can be a second billing counter, the kitchen screen, Partner, the kiosk or the token display. All data stays on the billing computer.
- On the billing computer: Settings, Other computers, add a device and choose what it is. It shows a code. On the other computer: Settings, connect to a billing computer, type the code. It finds the billing computer by itself on the same network; if not, type the address shown under the code.
- The link is encrypted with that code (Noise, NNpsk0), on TCP and UDP port 47821. Each kind of device can only do its own work: a kitchen screen cannot take payments. Removing a device stops it at once.
- When the billing computer is off or out of reach, the others say so in red, take no orders, and carry on when it is back.
- Windows asks once whether BolPOS may use the network. Without a yes, no other computer can connect.
- `crates/core/src/devices.rs` has the rules, `billing/src-tauri/src/till.rs` the two ends.

## Bill photo
Buy, Bill photo reads a printed or handwritten supplier bill and fills in vendor, bill number, items, amounts and prices. A person compares each line with the photo, and only "Put in stock" changes anything. The same bill number from the same vendor is refused the second time.
- It needs internet and the restaurant's own Claude API key (Settings, Online AI). The key stays in the database of the billing computer, not encrypted.
- The photo and the names of ingredients and vendors go to Anthropic, which can keep them for 30 days. Nothing else in the app sends data out this way.
- It uses `claude-opus-5-6`, and Anthropic's automatic fallback model if that one declines.
- Tried only with pretended answers so far, not with a real key and real bills.

## Partner
Partner is for customers only. Staff use the main app.

It uses this computer's microphone.
- It listens all the time, on this computer only, and drops everything that does not start with "Hey Partner" or follow a press of its button. The billing microphone button goes first when both want to listen.
- The spoken order is shown with − and +, then "cash" or "UPI" is said or pressed. A slip marked NOT PAID YET is printed if a printer is chosen.
- For UPI the name and mobile number are saved before the QR appears. The QR has the exact amount.
- The order appears on top of the billing page with "Paid in Cash" or "UPI received". Only then does the kitchen get the ticket and the customer the token. The screen also shows which tokens are ready.
- More dishes after that are a new order with its own payment and token.
- It speaks its replies when the computer has a Hindi (or English) voice installed. Otherwise it shows them.
- `crates/core/src/partner.rs` has the rules, `billing/ui/src/partner.rs` the screen.

## Voice first
The microphone on every page of the main app (or F2) takes orders and everything else. The same words can be typed in the box on the Billing page. Orders go straight on the bill. Everything else is shown first, and one click saves it.
- Stock: "दस किलो प्याज आया", "डेढ़ लीटर दूध खराब हो गया", "आधा किलो मक्खन इस्तेमाल हुआ", "टमाटर खत्म", "तीन लीटर तेल बचा है", "चीनी कितनी है?". Common ingredients are known by their Hindi names, and each can have more names (Stock, Edit).
- Goods that came in need a photo of the bill, from a file or the computer's camera. With the online AI set up, the bill is read and compared with what was said, and every difference is shown. Without it, the person compares.
- Without a bill it is a photo of the goods, and they go in stock when the owner approves on the Stock page. The owner's PIN is set on the Staff page. Until then anybody can approve. Cash paid for such goods counts as an expense at once.
- Cash expenses: "दूध के दो सौ रुपये दिए".
- Menu: "मसाला चाय का दाम पैंतीस रुपये करो", "मेन्यू में नया आइटम पनीर रोल एक सौ बीस रुपये".
- "टेबल चार कैश" opens the payment, "रिपोर्ट दिखाओ" opens a page.
- Refunds and deleting are not done by voice.
- Of 92 sentences in 4 computer voices, 83 were understood, 1 gave a wrong dish name to correct on the screen, and 8 were refused. Real people have not been measured yet.
- `crates/core/src/note.rs` decides what a sentence is about; `moved.rs` reads stock, `spent.rs` money, `dishes.rs` the menu.

### Staff
- The Staff page keeps the list. "Teach voice" records three sentences, and the app then fills in who is speaking. CAM++ from 3D-Speaker (Apache 2.0) does this on this computer; voice packs from before 0.9.0 fetch it once (28 MB). Only numbers that describe the voice are saved, no recording, and they are deleted with the person.
- A voice it does not know is chosen from the list. What was said, by whom, and the photo are listed on the Staff page for the day and kept for 90 days.
- Measured on recordings of 65 Hindi speakers with some noise added, 6 of them as staff: 96 of 100 sentences get the right name, and 6 of 100 from strangers get a name by mistake. That is why the name is always shown. Not yet measured with real people at a counter. It does not guard against somebody playing a recording.

## Voice
- The first press downloads a 230 MB voice pack from Hugging Face, once. After that it works without internet. Recordings stay in memory and are never saved or sent.
- The engine is AI4Bharat's IndicConformer for Hindi (MIT), run by sherpa-onnx (Apache 2.0), with Silero (MIT) noticing when the person has stopped talking. It was chosen over Whisper-based Hinglish models and Shruti because it writes down what was said by sound, also for dialect words and in noise.
- `crates/core/src/spoken.rs` matches by sound, so mixed Hindi and English, Bhojpuri or Haryanvi numbers, joined words and misheard sounds still work. It asks again when a number has no dish, two dishes sound alike, or the count is unclear.
- `crates/core/src/heard.tsv` holds what the engine wrote for 55 orders read by 6 computer voices. Clean: 91% right, under 1% wrong, the rest refused. With loud talk behind: 54% right, 3% wrong, the rest refused. Real people have not been measured yet.
- To hear it without the app: `cargo run -p bolpos-voice --example hear -- <folder for the voice pack>`.

## Not here yet
- Taking dishes off a bill by voice.
- A manager PIN for refunds and discounts.
- Partner on a Raspberry Pi or Android.
- The staff, manager and owner apps.
