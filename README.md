# BolPOS: pilot MVP

A restaurant billing app for one Indian cafe or QSR. Staff can run stock by voice, and nobody types inventory.

## Open it
- Live: https://shubhj-gb247.github.io/bolpos/ . Or open `index.html` in Chrome on a laptop, tablet or Android phone. It works offline. The only exceptions are voice, which needs internet for Chrome's speech service, and bill scanning.
- For voice on a tablet or phone, the file must be served over https (GitHub Pages or Netlify). Opened from disk, Chrome may block the mic.
- Data is saved in that browser. Use Settings, then "Download backup", every day.

## What it does
| Area | Done |
|---|---|
| Billing | Tables plus takeaway, tap-to-add menu, search, qty +/−, discount %, GST (CGST/SGST, prices inclusive or exclusive), round-off |
| KOT | "Send KOT" prints only the new items. Kitchen screen with a Ready button |
| Payment | Cash, UPI or card. Dynamic UPI QR with the exact amount (any UPI app). Optional QR on the printed bill |
| Printing | 80mm thermal layout through the browser print dialog (bill, KOT, reprint) |
| Menu | Add/edit items, paste a menu from Excel/CSV, per-plate recipe, food cost % from purchase prices |
| Stock | Auto-deducted from recipes when a bill is settled, low-stock alerts, full history with reasons |
| Voice 🎤 | "add 5 kg onions", "dhai kilo tamatar aaya", "2 kg tomato wasted", "pyaz kitna hai", "table 3 two masala chai and one veg sandwich", "parcel 2 burger", "send KOT", "print bill table 3". Hindi/Hinglish numbers and names work. Asks to confirm before applying, unless that is switched off |
| Bill scan 📷 | Photo of a supplier bill → Claude reads the items → matched to stock → staff checks → added. A manual-entry fallback is included |
| Payments | Split payment (cash + UPI + card), on credit (khata), refunds with manager PIN and reason |
| Khata | Customer balances, WhatsApp reminder link, record payments. Vendor directory with dues and payments |
| Shifts | Start with opening cash, close with counted cash, short/extra shown and saved |
| Stock extras | Items switch off by themselves when stock runs out (or by hand), count sheet, expiry alerts from purchase dates, wastage tracking |
| Kitchen | Today's prep list from past sales on the same weekday, with what to buy |
| Prep items | Gravies, batters and doughs as stock items with their own recipe. "Make" uses up the raw items |
| FIFO | Stock is tracked in batches. Use-first hints, and expiring batches are used up first |
| Purchase orders | Drafted for everything low, grouped by last vendor, sent with one WhatsApp tap |
| Barcode | USB/Bluetooth scanner or the phone camera (Chrome on Android). Link a pack once, then scan to add stock |
| Kiosk | Self-order screen. Places a takeaway with a token number and sends the KOT. Staff PIN to exit |
| Second screens | Token display and customer display (bill + UPI QR). Open them from Settings on a second monitor of the same computer |
| Reports | Day net sales, bills, avg bill, cash/UPI/card/khata split, refunds, GST, item-wise sales, wastage, stock variance, shifts, CSV export |

**Indian languages.** Pick the language next to 🎤. Hindi works with or without an API key, whether spoken as Hinglish or in Devanagari: "पांच किलो प्याज आया", "टेबल 3 पर दो मसाला चाय", "पनीर कितना बचा है", "आज की सेल कितनी हुई", "टेबल 3 कैश से पेमेंट हो गया". Marathi, Gujarati, Punjabi, Bengali, Tamil, Telugu, Kannada and Malayalam go through Claude, so they need the API key. Claude also steps in when Hindi or English isn't understood. Replies are spoken in the chosen language.

You can also type any voice command in the billing search box and press Enter.

## Partner: the voice assistant, and the three apps
Partner is a counter-top device (a tablet or mini PC with a mic, speaker and receipt printer) that opens these pages in Chrome.

| Page | Who | What it does |
|---|---|---|
| `partner.html` | Customers | "Hey Partner, एक cold drink चाहिए" → checks the order → prints the slip → cash or UPI → token. Add-ons are a new order with their own payment and token |
| `pay.html` | Customer's phone | Opens from the QR on the slip (server only). Saves name and number first, then shows the UPI button, then the token |
| `index.html` | Operator | The billing screen. Shows Partner orders with **Paid in Cash** and **UPI received** |
| `staff.html` | Staff | Check-in/out with location, duty times, new stock by bill photo, voice or typing, cash expenses, camera alerts (view only), teach Partner my voice |
| `manager.html` | Manager | Starter set, still to be decided: today's report, approvals, attendance, alerts, stock, expenses |
| `owner.html` | Owner | Everything: staff and PINs, duty times, report, approvals, alerts, watch list, settings, pairing devices |
| `camera.html` | Partner device | Watches the counter, raises alerts with clips |

Rules live in one file, `src/core.js`, and are checked on every request, so a staff phone can't call an owner action.

### Run it
**Demo in one browser, no server:** open the GitHub Pages site. All pages share data inside that browser only.

**For real, with separate phones and devices:** run the server on the Partner device or on a small cloud machine. It is the same code.
```
npm install
npm run models          # voice ID and camera models, about 55 MB, once
ANTHROPIC_API_KEY=... CAMERA_URL=rtsp://user:pass@camera/stream npm start
```
Open `/owner.html`, enter the setup code printed in the terminal, then pair the billing screen, Partner and camera from Settings.

| Setting | Meaning |
|---|---|
| `PORT`, `HOST` | Default 8080 on all interfaces |
| `DATA_DIR` | Data and clips. Default `./data`. Back this folder up |
| `ANTHROPIC_API_KEY` | Bill photos and languages other than Hindi/English. Stays on the server |
| `AI_DAILY` | Most AI requests in a day, default 500 |
| `CAMERA_URL` | CCTV stream (RTSP). Needs `ffmpeg` |
| `SETUP_CODE` | Fixed setup code instead of a random one |

Phones need **https** for mic, camera and location. Put the server behind a host or proxy that provides it. Run one server per shop. For slips that print without a dialog, start Chrome with `--kiosk-printing`.

### How the trickier parts work
- **Partner checks new stock.** Unknown items, quantities over 3 times the usual, prices 40% away from last time, totals that don't match the bill and repeated bills go to the manager. The rest is added at once.
- **Voice ID** compares a voice code (CAM++ model, runs on the device) with the ones staff agreed to save. It can be fooled by a recording, so it labels who spoke. It is not a password. Partner refuses stock or expense entries from voices it doesn't know.
- **Camera.** It follows people from the counter to the exit. If someone leaves with a visible item (bottle, cup, food) and no payment arrives in time, an alert with a clip is raised. It can't tell a pocketed item, and groups who pay together can cause false alerts. The device should manage one look in under 1.5 seconds (a GPU helps). The page warns when it is slower.
- **Repeat visitors.** A face goes on the watch list only after a manager or owner has watched the clip and confirmed. It is deleted after 30 days (adjustable). Dismissed alerts lose their clip and face at once.
- **Privacy.** Put up a CCTV and face-matching notice. India's DPDP rules fully apply from May 2027, so get legal advice before using face matching with real customers.

### Not connected yet
- UPI payments are confirmed by the operator. Automatic confirmation needs a payment gateway account.
- Alerts reach the apps while they are open. Alerts to a closed phone need push messaging.
- "Hey Partner" uses Chrome's speech service, so the mic sound goes to Google while the page listens. A dedicated wake-word chip or model can replace it once the hardware is chosen.

## Decisions taken for the pilot
- Target: one outlet, an Indian cafe or QSR with 5–15 tables or counter service. Billing staff use one tablet or laptop and the kitchen uses one printer.
- The billing screen still works alone, with no server or login. The Partner, phone apps and camera need the server above. Zomato/Swiggy orders, an e-invoice API and UPI auto-confirm come later, once a customer is paying.
- Bill scanning calls the Claude API (Opus 5.5, about ₹2–5 per bill). The key is entered in Settings and stays on the device.

## Known limits (be upfront with the pilot)
- One billing screen per shop writes bills and stock. Partner, phones and camera connect to it through the server.
- UPI is "staff confirms received". The bank's payment callback isn't connected.
- Voice needs Chrome and internet. Typed commands work offline.

## Build and test
`./build.sh` turns `src/` into the pages at the top level. `npm test` runs the tests. `vendor/` holds the QR library (MIT, Kazuhiko Arase) and the voice-ID runtime (Apache-2.0, sherpa-onnx). The camera uses `@vladmandic/human` (MIT).
