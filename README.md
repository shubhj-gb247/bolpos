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

## Decisions taken for the pilot
- Target: one outlet, an Indian cafe or QSR with 5–15 tables or counter service. Billing staff use one tablet or laptop and the kitchen uses one printer.
- No server or login for the pilot. That means zero hosting cost and no setup at the restaurant. Multi-device sync, Zomato/Swiggy orders, an e-invoice API and UPI auto-confirm move to phase 2, once a customer is paying.
- Bill scanning calls the Claude API (Opus 5.5, about ₹2–5 per bill). The key is entered in Settings and stays on the device.

## Known limits (be upfront with the pilot)
- One device only. Two tablets do not share data yet.
- UPI is "staff confirms received". The bank's payment callback isn't connected.
- Voice needs Chrome and internet. Typed commands work offline.

## Build
`./build.sh` inlines `vendor/qrcode.js` (MIT, Kazuhiko Arase) into `src/app.html` and writes `index.html` (served by GitHub Pages).
