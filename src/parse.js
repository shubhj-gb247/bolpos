// Understands spoken and typed commands in English, Hinglish and Hindi. Shared by the billing screen, the Partner and the staff apps.
// Needs a global S = {menu, ingredients} and canMake(dish, qty).
// ---------- units ----------
const UNIT_ALIASES = {kg: "kg", kgs: "kg", kilo: "kg", kilos: "kg", kilogram: "kg", kilograms: "kg", kilogramme: "kg",
  g: "g", gm: "g", gms: "g", gram: "g", grams: "g", gramme: "g",
  l: "l", lt: "l", ltr: "l", ltrs: "l", litre: "l", litres: "l", liter: "l", liters: "l",
  ml: "ml", mls: "ml", millilitre: "ml", milliliter: "ml",
  pcs: "pcs", pc: "pcs", piece: "pcs", pieces: "pcs", nos: "pcs", packet: "pcs", packets: "pcs", pkt: "pcs", pkts: "pcs", pack: "pcs", packs: "pcs",
  dozen: "dozen"};
function convert(qty, from, to) {
  if (!from || from === to) return qty;
  if (from === "dozen") return convert(qty * 12, "pcs", to);
  if (from === "g" && to === "kg") return qty / 1000;
  if (from === "kg" && to === "g") return qty * 1000;
  if (from === "ml" && to === "l") return qty / 1000;
  if (from === "l" && to === "ml") return qty * 1000;
  return qty; // incompatible units: trust the number
}

// ---------- fuzzy matching ----------
function norm(s) { return String(s).toLowerCase().replace(/[^a-z0-9.ऀ-ॿ ]/g, " ").replace(/(?<!\d)\.|\.(?!\d)/g, " ").replace(/\s+/g, " ").trim(); }
const DV_V = {"अ": "a", "आ": "aa", "इ": "i", "ई": "ii", "उ": "u", "ऊ": "uu", "ए": "e", "ऐ": "ai", "ओ": "o", "औ": "au", "ऋ": "ri", "ऑ": "o"};
const DV_M = {"ा": "aa", "ि": "i", "ी": "ii", "ु": "u", "ू": "uu", "े": "e", "ै": "ai", "ो": "o", "ौ": "au", "ृ": "ri", "ॉ": "o", "ॅ": "e"};
const DV_C = {"क": "k", "ख": "kh", "ग": "g", "घ": "gh", "ङ": "n", "च": "ch", "छ": "chh", "ज": "j", "झ": "jh", "ञ": "n", "ट": "t", "ठ": "th", "ड": "d", "ढ": "dh", "ण": "n",
  "त": "t", "थ": "th", "द": "d", "ध": "dh", "न": "n", "प": "p", "फ": "ph", "ब": "b", "भ": "bh", "म": "m", "य": "y", "र": "r", "ल": "l", "व": "v", "श": "sh", "ष": "sh", "स": "s", "ह": "h",
  "क़": "q", "ख़": "kh", "ग़": "g", "ज़": "z", "ड़": "r", "ढ़": "rh", "फ़": "f"};
const NUKTA = {"ज": "z", "फ": "f", "ड": "r", "ढ": "rh", "क": "q", "ख": "kh", "ग": "g"};
// Devanagari -> rough Latin, good enough for fuzzy matching ("प्याज" -> "pyaaj", "पनीर" -> "paniir")
function translit(text) {
  let out = "", pend = false, last = "";
  const flush = () => { if (pend) out += "a"; pend = false; };
  for (const ch of text.normalize("NFC")) {
    if (DV_C[ch]) { flush(); out += DV_C[ch]; pend = true; last = ch; }
    else if (ch === "़") { if (NUKTA[last]) { out = out.slice(0, out.length - DV_C[last].length) + NUKTA[last]; } }
    else if (DV_M[ch]) { out += DV_M[ch]; pend = false; }
    else if (ch === "्") pend = false;
    else if (ch === "ं" || ch === "ँ") { flush(); out += "n"; }
    else if (ch === "ः") { flush(); out += "h"; }
    else if (DV_V[ch]) { flush(); out += DV_V[ch]; }
    else if (ch >= "०" && ch <= "९") { flush(); out += String(ch.charCodeAt(0) - 0x966); }
    else if (ch === "।") { flush(); out += " "; }
    else { if (/\s/.test(ch)) pend = false; else flush(); out += ch; } // schwa deletion at word end
  }
  return out; // final pending schwa dropped
}
// collapse spelling differences between Hinglish, English and transliterated Hindi
function phon(s) {
  return s.replace(/aa/g, "a").replace(/ee|ii/g, "i").replace(/oo|uu/g, "u").replace(/w/g, "v").replace(/ph/g, "f").replace(/z/g, "j").replace(/chh/g, "ch")
    .replace(/sh/g, "s").replace(/([kgtdb])h/g, "$1").replace(/q/g, "k").replace(/ay\b/g, "ai").replace(/(.)\1+/g, "$1");
}
function singular(w) { return w.length > 3 && w.endsWith("es") && !w.endsWith("ses") ? w.slice(0, -2) : (w.length > 3 && w.endsWith("s") ? w.slice(0, -1) : w); }
function lev(a, b) {
  const m = a.length, n = b.length; if (!m) return n; if (!n) return m;
  let prev = Array.from({length: n + 1}, (_, j) => j);
  for (let i = 1; i <= m; i++) { const cur = [i]; for (let j = 1; j <= n; j++) cur[j] = Math.min(prev[j] + 1, cur[j-1] + 1, prev[j-1] + (a[i-1] === b[j-1] ? 0 : 1)); prev = cur; }
  return prev[n];
}
function sim(q, c) {
  q = phon(norm(translit(String(q))).split(" ").map(singular).join(" ")); c = phon(norm(translit(String(c))).split(" ").map(singular).join(" "));
  if (!q || !c) return 0;
  if (q === c) return 1;
  if ((" " + c + " ").includes(" " + q + " ")) return 0.9 - Math.min(0.2, (c.length - q.length) / 60);
  if ((" " + q + " ").includes(" " + c + " ")) return 0.82;
  const qt = q.split(" "), ct = c.split(" ");
  let hit = 0; for (const t of qt) if (ct.some(x => x === t || (t.length > 3 && lev(t, x) <= 1))) hit++;
  const tok = (hit / qt.length) * 0.85 + (hit / ct.length) * 0.1;
  const ed = 1 - lev(q, c) / Math.max(q.length, c.length);
  return Math.max(tok, ed * 0.85);
}
function bestMatch(q, list) {
  let best = null, score = 0;
  for (const x of list) {
    let s = sim(q, x.name);
    if (x.aliases) { s = Math.max(s, sim(q, x.aliases) * 0.9); for (const a of x.aliases.split(/\s*[,;]\s*|\s+/)) if (a) s = Math.max(s, sim(q, a) * 0.92); }
    if (s > score) { score = s; best = x; }
  }
  return {item: best, score};
}

// ---------- voice / text command parser ----------
const NUMW = {zero: 0, one: 1, won: 1, two: 2, to: 2, too: 2, three: 3, four: 4, for: 4, five: 5, six: 6, seven: 7, eight: 8, nine: 9, ten: 10,
  eleven: 11, twelve: 12, thirteen: 13, fourteen: 14, fifteen: 15, sixteen: 16, seventeen: 17, eighteen: 18, nineteen: 19, twenty: 20,
  thirty: 30, forty: 40, fifty: 50, sixty: 60, seventy: 70, eighty: 80, ninety: 90, hundred: 100,
  half: 0.5, quarter: 0.25,
  ek: 1, do: 2, teen: 3, char: 4, chaar: 4, panch: 5, paanch: 5, chhe: 6, che: 6, chhah: 6, saat: 7, sat: 7, aath: 8, aat: 8, nau: 9, das: 10,
  gyarah: 11, barah: 12, pandrah: 15, bees: 20, tees: 30, chalis: 40, pachas: 50, pachaas: 50, sau: 100,
  aadha: 0.5, adha: 0.5, dedh: 1.5, dhai: 2.5, dhaai: 2.5, sawa: 1.25,
  "डेढ़": 1.5, "ढाई": 2.5, "सवा": 1.25, "ग्यारह": 11, "बारह": 12, "पंद्रह": 15, "बीस": 20, "पच्चीस": 25, "तीस": 30, "चालीस": 40, "पचास": 50, "सौ": 100, "एक": 1, "दो": 2, "तीन": 3, "चार": 4, "पांच": 5, "पाँच": 5, "छह": 6, "सात": 7, "आठ": 8, "नौ": 9, "दस": 10, "आधा": 0.5, "डेढ़": 1.5, "ढाई": 2.5};
const HINDI_WORDS = {
  "किलोग्राम": "kilo", "किलो": "kilo", "ग्राम": "gram", "लीटर": "litre", "मिलीलीटर": "ml", "पैकेट": "packet", "पीस": "piece", "दर्जन": "dozen", "नग": "piece",
  "टेबल": "table", "टेबिल": "table", "मेज़": "table", "मेज": "table", "पार्सल": "parcel", "टेकअवे": "takeaway",
  "आ गया": "received", "आ गई": "received", "आया": "received", "आई": "received", "आए": "received", "मिला": "received", "जमा करो": "add", "जमा": "add", "डालो": "add", "डाल दो": "add", "जोड़ो": "add", "जोड़ दो": "add", "जोड़": "add", "ऐड": "add",
  "खराब": "wasted", "ख़राब": "wasted", "बर्बाद": "wasted", "फेंका": "wasted", "फेंक दिया": "wasted", "सड़ गया": "wasted", "इस्तेमाल": "used", "यूज़": "used", "खत्म": "used", "ख़त्म": "used", "निकाला": "used", "लगा": "used",
  "कितना": "how much", "कितनी": "how much", "कितने": "how much", "बचा": "left", "बची": "left", "बचे": "left", "स्टॉक": "stock",
  "बिल": "bill", "केओटी": "kot", "के ओ टी": "kot", "किचन": "kitchen", "रसोई": "kitchen", "भेजो": "send", "भेज दो": "send", "प्रिंट": "print", "निकालो": "print",
  "नकद": "cash", "कैश": "cash", "यूपीआई": "upi", "कार्ड": "card", "पेमेंट": "payment", "भुगतान": "payment", "चुकता": "payment", "सेटल": "settle", "हो गया": "done",
  "बिक्री": "sales", "सेल": "sales", "कमाई": "sales", "कलेक्शन": "sales", "आज": "today", "और": "and", "तथा": "and",
  "चाय": "chai", "कॉफी": "coffee", "कॉफ़ी": "coffee", "सैंडविच": "sandwich", "बर्गर": "burger", "फ्राइज़": "fries", "फ्राइज": "fries", "मैगी": "maggi", "पाव भाजी": "pav bhaji", "पनीर": "paneer", "प्याज": "onion", "प्याज़": "onion", "टमाटर": "tomato", "दूध": "milk", "आलू": "potato", "चीनी": "sugar", "तेल": "oil", "मक्खन": "butter", "ब्रेड": "bread",
  "चाहिए": "chahiye", "चाहिये": "chahiye", "कोल्ड ड्रिंक": "cold drink", "कोल्डड्रिंक": "cold drink", "कोल्ड": "cold", "ठंडा": "cold drink", "पानी": "water",
  "रुपये": "rupees", "रुपए": "rupees", "रुपया": "rupees", "रूपये": "rupees", "रूपए": "rupees", "खर्चा": "kharcha", "खर्च": "kharcha", "एलपीजी": "lpg", "गैस": "gas",
  "स्कैन": "scan", "फोटो": "photo", "फ़ोटो": "photo"};
const HINDI_KEYS = Object.keys(HINDI_WORDS).sort((a, b) => b.length - a.length);
function wordsToNums(text) {
  text = text.replace(/[०-९]/g, d => String(d.charCodeAt(0) - 0x966));
  text = text.replace(/(\d+)\s*(?:hundred|sau|सौ)(?=\s|$)/g, (_, n) => n * 100).replace(/(\d+)\s*(?:thousand|hazaar|hazar|हज़ार|हजार)(?=\s|$)/g, (_, n) => n * 1000);
  for (const h of HINDI_KEYS) text = text.split(h).join(" " + HINDI_WORDS[h] + " ");
  const toks = text.split(/\s+/).filter(Boolean), out = [];
  for (let i = 0; i < toks.length; i++) {
    const t = toks[i], next = toks[i + 1] || "";
    if (t in NUMW) {
      // "to"/"too"/"for"/"do" only count as numbers when followed by something that looks like a quantity target
      if (["to", "too", "for", "do", "sat", "che"].includes(t) && (!next || /^(the|a|me|my|you|it|is|and)$/.test(next))) { out.push(t); continue; }
      let v = NUMW[t];
      if (["hundred", "sau", "सौ"].includes(next)) { v *= 100; i++; const x = NUMW[toks[i+1]]; if (x >= 10 && x < 100 && !["to", "too", "for"].includes(toks[i+1])) { v += x; i++; } }
      else if (["thousand", "hazaar", "hazar", "हज़ार", "हजार"].includes(next)) { v *= 1000; i++; }
      else if (v >= 20 && v < 100 && v % 10 === 0 && toks[i+1] in NUMW && NUMW[toks[i+1]] < 10 && NUMW[toks[i+1]] >= 1) { v += NUMW[toks[i+1]]; i++; }
      if (["and", "aur"].includes(toks[i+1]) && ["half", "aadha"].includes(toks[i+2])) { v += 0.5; i += 2; }
      out.push(String(v));
    } else if (t === "a" || t === "an") {
      out.push(/^(kg|kilo|litre|liter|dozen|packet|piece)/.test(next) ? "1" : t);
    } else out.push(t);
  }
  return out.join(" ");
}
function splitItems(text) {
  return text.split(/\s*(?:,|\band\b|\baur\b|&|\bplus\b|\bthen\b)\s*/).map(s => s.trim()).filter(Boolean).flatMap(numberSplit);
}
// "2 masala chai 1 cold coffee 3 fries" -> three items; "chai 2 coffee 1" -> two items
function numberSplit(seg) {
  const toks = seg.split(" ").filter(Boolean), isNum = t => /^\d+(\.\d+)?$/.test(t);
  if (toks.filter(isNum).length < 2) return [seg];
  const out = []; let cur = [];
  if (isNum(toks[0])) { for (const t of toks) { if (isNum(t) && cur.length) { out.push(cur.join(" ")); cur = []; } cur.push(t); } }
  else for (let k = 0; k < toks.length; k++) { cur.push(toks[k]); if (isNum(toks[k])) { if (UNIT_ALIASES[toks[k + 1]]) cur.push(toks[++k]); out.push(cur.join(" ")); cur = []; } }
  if (cur.length) { if (out.length && !cur.some(isNum)) out[out.length - 1] += " " + cur.join(" "); else out.push(cur.join(" ")); }
  return out;
}
// "masala chai cold coffee pav bhaji" (no numbers, no "and") -> split into names found in the list
function segmentNames(name, list) {
  const toks = name.split(" ").filter(Boolean);
  if (toks.length < 2 || toks.length > 12 || bestMatch(name, list).score >= 0.85) return [name];
  const n = toks.length, best = [{pieces: 0, sum: 0, cut: []}];
  for (let j = 1; j <= n; j++) for (let i = 0; i < j; i++) {
    if (!best[i]) continue; const sc = bestMatch(toks.slice(i, j).join(" "), list).score; if (sc < 0.75) continue;
    // score per word covered, so one exact name per span beats one long fuzzy match
    const cand = {pieces: best[i].pieces + 1, sum: best[i].sum + sc * (j - i), cut: [...best[i].cut, toks.slice(i, j).join(" ")]};
    if (!best[j] || cand.sum > best[j].sum + 0.01 || (Math.abs(cand.sum - best[j].sum) <= 0.01 && cand.pieces < best[j].pieces)) best[j] = cand;
  }
  return best[n] && best[n].pieces >= 2 ? best[n].cut : [name];
}
// parses "5 kg onions", "onion 5 kg", "2 paneer tikka", "paneer tikka" -> {qty, unit, name}
function parseQtyItem(seg) {
  seg = seg.replace(/\b(of|ka|ki|ke|the|please|plz)\b/g, " ").replace(/\s+/g, " ").trim();
  const unitRe = "(" + Object.keys(UNIT_ALIASES).sort((a, b) => b.length - a.length).join("|") + ")";
  let m = seg.match(new RegExp("^(\\d+(?:\\.\\d+)?)\\s*" + unitRe + "?\\b\\s*(.*)$"));
  if (m) return {qty: parseFloat(m[1]), unit: m[2] ? UNIT_ALIASES[m[2]] : null, name: m[3].trim()};
  m = seg.match(new RegExp("^(.*?)\\s+(\\d+(?:\\.\\d+)?)\\s*" + unitRe + "?$"));
  if (m) return {qty: parseFloat(m[2]), unit: m[3] ? UNIT_ALIASES[m[3]] : null, name: m[1].trim()};
  return {qty: null, unit: null, name: seg};
}
function parseCommand(raw) {
  let t = " " + norm(translit(wordsToNums(norm(String(raw).replace(/[,;،।|]/g, " and "))))) + " ";
  // Hindi filler words that carry no meaning for the POS
  t = t.replace(/\b(par|pe|pr|ka|ki|ke|ko|se|men|mein|me|hai|hain|hua|hui|hue|ho|gaya|gayi|gai|gae|karo|kar|kardo|dena|dijiye|jara|zara|vala|vali|vale|bhai|ji|abhi|na)\b/g, " ").replace(/\s+/g, " ");
  t = t.replace(/(\d)\s*(kg|g|ml|l)\b/g, "$1 $2");
  const res = {raw, type: null};
  let tbl0 = t.match(/\b(?:table|tabel|tebal|t)\s*(?:number|no)?\s*(\d+)\b/);
  if (/\b(sales|sale|bikri|kamai|collection|galla)\b/.test(t) && !/\b(add|received)\b/.test(t)) return {...res, type: "sales"};
  const payM = t.match(/\b(cash|upi|card|gpay|phonepe|paytm|online)\b/);
  if (/\b(settle|payment|paid|pay|done|close bill|chukta)\b/.test(t) && payM && tbl0) return {...res, type: "settle", table: "T" + tbl0[1], mode: payM[1] === "cash" ? "cash" : payM[1] === "card" ? "card" : "upi"};
  const ex = parseExpense(t); if (ex && !tbl0) return {...res, type: "expense", ...ex};
  // bill / kot commands
  let tbl = t.match(/\b(?:table|tabel|tebal|t)\s*(?:number|no)?\s*(\d+)\b/);
  const isTake = /\b(takeaway|take away|parcel|packing|pack)\b/.test(t);
  if (/\b(print|generate|nikalo|banao|make|show)?\s*bill\b/.test(t) && !/\b(supplier|scan|photo)\b/.test(t) && (tbl || /\b(print|this|current)\b/.test(t))) {
    return {...res, type: "bill", table: tbl ? "T" + tbl[1] : null};
  }
  if (/\b(send|print|bhejo)?\s*(kot|k o t|kitchen order)\b/.test(t)) return {...res, type: "kot", table: tbl ? "T" + tbl[1] : null};
  if (/\b(scan|photo)\b.*\bbill\b/.test(t)) return {...res, type: "scan"};
  // stock query
  if (/\b(how much|how many|kitna|kitni|kitne|stock of|check stock|stock check|left|bacha|bachi)\b/.test(t)) {
    const name = t.replace(/\b(how much|how many|kitna|kitni|kitne|stock of|check stock|stock check|stock|is|are|left|bacha|bachi|hai|there|we|have|do|in|of|the)\b/g, " ").trim();
    const m = bestMatch(name, S.ingredients);
    return {...res, type: "query", ing: m.score > 0.5 ? m.item : null, name};
  }
  // stock out (used / wasted)
  const outRe = /\b(used|use|wasted|waste|wastage|spoiled|spoilt|expired|kharab|khatam|minus|remove|reduce|less|nikala|gira)\b/;
  const inRe = /\b(add|added|received|receive|got|came|aaya|aayi|aaye|stock in|purchase|purchased|bought|plus|jodo|daalo|dalo|delivered|delivery|naya)\b/;
  const orderHint = tbl || isTake || /\b(order|serve|lagao|laga do|chahiye)\b/.test(t);
  if (outRe.test(t) && !orderHint) {
    const body = t.replace(outRe, " ").replace(/\b(stock|from|in|for|today|aaj|ho gaya|gaya|gayi|hai|ka|ki|ke)\b/g, " ");
    return {...res, type: "stock", sign: -1, reason: /\b(waste|wasted|wastage|spoiled|spoilt|expired|kharab|gira)\b/.test(t) ? "Wastage" : "Used", lines: stockLines(body)};
  }
  // order or stock in: decide by what the words match better
  const body = t.replace(inRe, " ").replace(/\b(?:table|tabel|tebal)\s*(?:number|no)?\s*\d+\b/, " ").replace(/\b(takeaway|take away|parcel|packing|pack|order|serve|lagao|laga do|chahiye|to|in|on|for|stock|new)\b/g, " ");
  const segs = splitItems(body);
  let menuScore = 0, ingScore = 0, hasUnit = false;
  for (const s of segs) { const p = parseQtyItem(s); if (p.unit && p.unit !== "pcs") hasUnit = true; menuScore += bestMatch(p.name, S.menu).score; ingScore += bestMatch(p.name, S.ingredients).score; }
  const strongIn = /\b(received|receive|got|came|aaya|aayi|aaye|delivered|delivery|purchase|purchased|bought)\b/.test(t);
  if (!orderHint && (hasUnit || (strongIn && ingScore >= 0.5 * segs.length) || (inRe.test(t) && ingScore > menuScore + 0.05) || (ingScore > menuScore + 0.15))) {
    return {...res, type: "stock", sign: 1, reason: "Purchase", lines: stockLines(body)};
  }
  const lines = segs.flatMap(s => { const p = parseQtyItem(s); return segmentNames(p.name, S.menu).map((nm, k) => ({...p, name: nm, qty: k ? 1 : p.qty})); }).map(p => { const m = bestMatch(p.name, S.menu); const item = m.score >= 0.55 ? m.item : null;
    return {qty: p.qty || 1, heard: p.name, item: item && canMake(item, p.qty || 1) ? item : null, out: item && !canMake(item, p.qty || 1) ? item : null}; });
  return {...res, type: "order", table: tbl ? "T" + tbl[1] : (isTake ? "NEW_TAKEAWAY" : null), lines};
}
function stockLines(body) {
  return splitItems(body).flatMap(s => { const p = parseQtyItem(s); return segmentNames(p.name, S.ingredients).map((nm, k) => ({...p, name: nm, qty: k ? null : p.qty, unit: k ? null : p.unit})); }).map(p => {
    const m = bestMatch(p.name, S.ingredients);
    const ing = m.score >= 0.55 ? m.item : null;
    let qty = p.qty == null ? 1 : p.qty;
    if (ing) qty = convert(qty, p.unit, ing.unit);
    return {ing, heard: p.name, qty: Math.round(qty * 1000) / 1000, unit: p.unit};
  }).filter(l => l.heard);
}

// "doodh 200 rupaye", "LPG 1100 cash diya", "kharcha 50 auto" -> {amount, note, mode}
function parseExpense(t) {
  const cue = /\b(rupees?|rupay|rupaye|rupiya|rupaiya|rs|inr|kharcha|kharch|expense|spent)\b/; if (!cue.test(t)) return null;
  const m = t.match(/\b(\d+(?:\.\d+)?)\s*(?:rupees?|rupay|rupaye|rupiya|rupaiya|rs|inr)\b/) || t.match(/\b(?:rs|inr|rupees?)\s*(\d+(?:\.\d+)?)\b/) || t.match(/\b(\d+(?:\.\d+)?)\b(?!\s*(?:kg|kilo|kilos|l|litre|litres|liter|liters|g|gram|grams|ml|pcs|piece|pieces|packet|packets|dozen|cylinder|cylinders)\b)/);
  if (!m || !(+m[1] > 0)) return null;
  const note = t.replace(m[0], " ").replace(cue, " ").replace(/\b(rupees?|rupay|rupaye|rs|inr|kharcha|kharch|expense|spent|cash|upi|nakad|die|diya|diye|di|liya|laya|laye|aaya|paid|payment|pay|received|add|for|on|of|to|in|the|and|aur|liye|vaste|today|aaj|i|main|maine|hum|humne)\b/g, " ").replace(/\s+/g, " ").trim();
  return {amount: +m[1], note, mode: /\b(upi|gpay|phonepe|paytm|online)\b/.test(t) ? "upi" : "cash"};
}
// What a customer says at the Partner is always an order, never a command.
function parseCustomer(raw) {
  const t = String(raw).replace(/(मुझे|हमें|हमको|मुझको|दे दो|दे दीजिए|दे दीजिये|दीजिए|दीजिये|देना|प्लीज़|प्लीज|भैया|भाई|और हाँ|करना है|कर दो)/g, " ").replace(/\b(please|plz|give me|i want|i would like|i'd like|can i have|can i get|get me|mujhe|humein|hame|de do|dedo|dijiye|dena|bhaiya|ek plate|some)\b/gi, m => /plate/i.test(m) ? "1" : " ");
  const c = parseCommand("parcel " + t + " chahiye"); if (c.type !== "order") return {raw, lines: []};
  return {raw, lines: c.lines.filter(l => l.heard || l.item || l.out)};
}
