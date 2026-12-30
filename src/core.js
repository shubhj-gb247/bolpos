// BolPOS shared core: every rule about who may do what, in one place.
// The same file runs in three spots: on the Partner device, on a cloud server (server/server.js),
// or inside one browser for a demo without any server (src/client.js).
(function (root) {
"use strict";
const DAY = 864e5, STAFF = ["staff", "manager", "owner"], BOSS = ["manager", "owner"], OWNER = ["owner"], DEVICES = ["pos", "partner", "camera"];
class OpError extends Error { constructor(msg, code = 400) { super(msg); this.code = code; } }
const fail = (msg, code) => { throw new OpError(msg, code); };
const r2 = n => Math.round(n * 100) / 100;
const str = (v, max = 200) => String(v == null ? "" : v).trim().slice(0, max);
const num = v => { const n = Number(v); return Number.isFinite(n) ? n : 0; };
const phone10 = v => { let d = String(v || "").replace(/\D/g, ""); if (d.length === 12 && d.startsWith("91")) d = d.slice(2); if (d.length === 11 && d[0] === "0") d = d.slice(1); return /^[6-9]\d{9}$/.test(d) ? d : ""; };
const vec = v => Array.isArray(v) && v.length >= 32 && v.length <= 2048 && v.every(x => typeof x === "number" && Number.isFinite(x)) ? v.map(x => Math.round(x * 1e4) / 1e4) : null;
function cosine(a, b) { if (!a || !b || a.length !== b.length) return -1; let d = 0, x = 0, y = 0; for (let i = 0; i < a.length; i++) { d += a[i] * b[i]; x += a[i] * a[i]; y += b[i] * b[i]; } return x && y ? d / Math.sqrt(x * y) : -1; }
function metres(a, b) { const R = 6371000, r = Math.PI / 180, p = (b.lat - a.lat) * r, q = (b.lng - a.lng) * r; const h = Math.sin(p / 2) ** 2 + Math.cos(a.lat * r) * Math.cos(b.lat * r) * Math.sin(q / 2) ** 2; return Math.round(2 * R * Math.asin(Math.sqrt(h))); }
// same rounding as the billing screen, so slip, QR and bill always agree
function orderTotal(lines, incl) { let sub = 0, tax = 0; for (const l of lines) { const x = l.price * l.qty; if (incl) { const b = x / (1 + l.gst / 100); sub += b; tax += x - b; } else { sub += x; tax += x * l.gst / 100; } } return Math.round(sub + tax); }

function blank() {
  return {v: 1, settings: {lat: null, lng: null, radius: 150, grace: 10, autoStock: true, faceDays: 30, faceMatch: 0.65, payWindow: 120, needItem: true},
    staff: [], sessions: [], pairing: [], fails: {}, attendance: [], expenses: [], stock: [], porders: [], alerts: [], watch: [], voicelog: [], visits: [],
    hub: {t: 0, menu: [], ingredients: [], shop: {name: "BolPOS", upi: "", incl: false}, days: {}, payments: []}, seq: {}};
}

// env: load() -> data|null, save(data), now(), id(bytes) -> hex, hash(text, salt) -> string, delClip(id), setupCode (server only), local (true = one-browser demo)
function createCore(env) {
  const D = Object.assign(blank(), env.load() || {});
  D.settings = Object.assign(blank().settings, D.settings); D.hub = Object.assign(blank().hub, D.hub);
  const now = () => env.now(), tz = (env.tzMin == null ? 330 : env.tzMin) * 60e3; // India time by default
  const dayKey = t => new Date(t + tz).toISOString().slice(0, 10), dow = t => new Date(t + tz).getUTCDay(), minOfDay = t => { const d = new Date(t + tz); return d.getUTCHours() * 60 + d.getUTCMinutes(); };
  const next = key => { const k = key + ":" + dayKey(now()); if (D.seq.day !== dayKey(now())) D.seq = {day: dayKey(now())}; D.seq[k] = (D.seq[k] || 0) + 1; return D.seq[k]; };
  const byId = id => D.staff.find(s => s.id === id);
  const nameOf = id => (byId(id) || {}).name || "";
  const pub = s => ({id: s.id, name: s.name, role: s.role, phone: s.phone, active: s.active, duty: s.duty || {}, voice: !!(s.voice && s.voice.length)});
  const active = role => s => s.active && s.role === role;

  // ---- who is calling ----
  function whoIs(ctx) {
    if (ctx.token) {
      const h = env.hash(ctx.token, "session"), ses = D.sessions.find(x => x.h === h);
      if (ses && ses.device) return {role: ses.device, device: true};
      if (ses && now() - ses.t < 30 * DAY) { const s = byId(ses.sid); if (s && s.active) return {role: s.role, sid: s.id}; }
    }
    if (env.local && DEVICES.includes(ctx.dev)) return {role: ctx.dev, device: true};
    return {role: "public"};
  }
  function newSession(extra) { const token = env.id(24); D.sessions.push({h: env.hash(token, "session"), t: now(), ...extra}); return token; }
  // On a shared device the speaker is only trusted as "said to be": it is stored with how it was recognised.
  const actor = (me, p) => me.sid ? {sid: me.sid, how: "login"} : (byId(p.sid) ? {sid: p.sid, how: p.how === "voice" ? "voice" : "picked"} : {sid: null, how: "device"});

  function late(s, t) { const d = (s.duty || {})[dow(t)]; if (!d) return 0; const [h, m] = d[0].split(":").map(Number), x = minOfDay(t) - (h * 60 + m); return x > D.settings.grace ? x : 0; }
  function place(p) {
    const s = D.settings, lat = Number(p.lat), lng = Number(p.lng), has = p.lat != null && p.lng != null && Math.abs(lat) <= 90 && Math.abs(lng) <= 180;
    if (!has) return {t: now(), at: "unknown"};
    const o = {t: now(), lat, lng, acc: Math.round(num(p.acc))};
    if (s.lat == null) return {...o, at: "unset"};
    o.dist = metres(s, o); o.at = o.dist <= s.radius + Math.min(o.acc, 100) ? "shop" : "away"; return o;
  }

  // ---- "Partner verifies the bill" ----
  function checkStock(x) {
    const out = [], ings = D.hub.ingredients;
    if (!x.lines.length) out.push("No items found");
    for (const l of x.lines) {
      const i = ings.find(i => i.id === l.ing);
      if (!i) { out.push(`"${l.name}" is not in the stock list`); continue; }
      if (!(l.qty > 0)) { out.push(`${i.name}: quantity missing`); continue; }
      if (i.usual && l.qty > i.usual * 3) out.push(`${i.name}: ${l.qty} ${i.unit} is over 3 times the usual ${i.usual}`);
      else if (!i.usual && i.low && l.qty > i.low * 20) out.push(`${i.name}: ${l.qty} ${i.unit} looks very high`);
      if (l.amount > 0 && i.rate) { const rate = l.amount / l.qty; if (rate > i.rate * 1.4 || rate < i.rate * 0.6) out.push(`${i.name}: ₹${r2(rate)} per ${i.unit}, last time ₹${r2(i.rate)}`); }
    }
    const sum = r2(x.lines.reduce((a, l) => a + (l.amount || 0), 0));
    if (x.source === "photo" && x.total > 0 && sum > 0 && (sum > x.total * 1.05 || sum < x.total * 0.75)) out.push(`Items add up to ₹${sum}, but the bill says ₹${x.total}`);
    const key = y => y.lines.map(l => l.ing + ":" + l.qty).sort().join("|");
    if (D.stock.some(y => y !== x && y.status !== "rejected" && now() - y.t < DAY && key(y) === key(x) && y.supplier.toLowerCase() === x.supplier.toLowerCase())) out.push("Same bill was already added in the last 24 hours");
    return out;
  }
  const cleanLines = a => (Array.isArray(a) ? a : []).slice(0, 80).map(l => { const i = D.hub.ingredients.find(i => i.id === l.ing); return {name: str(l.name || (i || {}).name, 80), ing: i ? i.id : "", qty: Math.max(0, num(l.qty)), unit: i ? i.unit : str(l.unit, 10), amount: Math.max(0, num(l.amount)), exp: /^\d{4}-\d\d-\d\d$/.test(l.exp || "") ? l.exp : ""}; });
  function addExpense(a, amount, note, mode, extra) { const e = {id: env.id(6), t: now(), sid: a.sid, how: a.how, amount: r2(amount), note, mode, ...extra}; D.expenses.push(e); return e; }

  // ---- partner orders ----
  const findOrder = id => D.porders.find(o => o.id === id) || fail("Order not found", 404);
  const payLink = o => D.hub.shop.upi ? `upi://pay?pa=${encodeURIComponent(D.hub.shop.upi)}&pn=${encodeURIComponent(D.hub.shop.name)}&am=${o.total.toFixed(2)}&cu=INR&tr=${o.ref}&tn=${encodeURIComponent("Order " + o.no)}` : null;
  // the UPI link leaves the server only after the customer's name and number are stored
  const viewOrder = o => ({id: o.id, no: o.no, t: o.t, lines: o.lines, total: o.total, pay: o.pay, status: o.status, token: o.token || null, ready: !!o.ready, parentNo: o.parentNo || null, named: !!o.customer, link: o.customer && o.status === "waiting" ? payLink(o) : null, upi: !!D.hub.shop.upi, shop: D.hub.shop.name});
  const listOrder = o => ({...viewOrder(o), customer: o.customer || null, billNo: o.billNo || null, ref: o.ref});

  const alertView = a => ({id: a.id, t: a.t, kind: a.kind, note: a.note, clips: a.clips, status: a.status, seen: Object.keys(a.seen || {}), by: nameOf(a.by), decidedAt: a.decidedAt, hasFace: !!a.face, first: a.first || null});
  function dropClips(a) { for (const c of a.clips || []) env.delClip && env.delClip(c); a.clips = []; }

  function sweep() {
    const t = now(), s = D.settings; if (D.swept && t - D.swept < 6e4) return false; D.swept = t;
    for (const o of D.porders) if (o.status === "waiting" && t - o.t > 3 * 36e5) o.status = "cancelled";
    for (const a of D.alerts) { // faces and clips never stay longer than they are needed
      if (a.status === "new" && t - a.t > 7 * DAY) { a.status = "expired"; a.face = null; dropClips(a); }
      if (a.status === "confirmed" && t - a.t > s.faceDays * DAY) { a.face = null; dropClips(a); }
    }
    D.watch = D.watch.filter(w => w.until > t);
    D.porders = D.porders.filter(o => t - o.t < 60 * DAY); D.alerts = D.alerts.filter(a => t - a.t < 180 * DAY); D.visits = D.visits.filter(v => t - v.t < 60 * DAY);
    D.voicelog = D.voicelog.filter(v => t - v.t < 60 * DAY).slice(-5000); D.stock = D.stock.filter(x => t - x.t < 400 * DAY); D.attendance = D.attendance.filter(x => t - x.in.t < 400 * DAY); D.expenses = D.expenses.filter(x => t - x.t < 400 * DAY);
    D.sessions = D.sessions.filter(x => x.device || t - x.t < 30 * DAY); D.pairing = D.pairing.filter(x => t - x.t < 9e5);
    for (const k of Object.keys(D.hub.days)) if (new Date(k).getTime() < t - 400 * DAY) delete D.hub.days[k];
    return true;
  }


  const ops = {
    // ---- first start and login ----
    status: [null, (p, me) => ({ready: D.staff.some(active("owner")), role: me.role, me: me.sid ? pub(byId(me.sid)) : null, shop: D.hub.shop.name, needsCode: !!env.setupCode, local: !!env.local})],
    "owner.create": [null, p => {
      if (D.staff.some(active("owner"))) fail("An owner already exists", 403);
      if (env.setupCode && String(p.code || "") !== env.setupCode) fail("Wrong setup code", 403);
      const name = str(p.name, 60), ph = phone10(p.phone); if (!name) fail("Name needed"); if (!ph) fail("Enter a 10-digit mobile number"); if (!/^\d{6,12}$/.test(p.pin || "")) fail("Owner PIN must be at least 6 digits");
      const salt = env.id(8), s = {id: env.id(6), name, phone: ph, role: "owner", active: true, duty: {}, salt, pin: env.hash(p.pin, salt)}; D.staff.push(s);
      return {token: newSession({sid: s.id}), me: pub(s)};
    }],
    login: [null, p => {
      const ph = phone10(p.phone), key = ph || "bad", f = D.fails[key] || {n: 0, t: 0};
      if (f.n >= 5 && now() - f.t < 9e5) fail("Too many wrong tries. Wait 15 minutes.", 429);
      const s = D.staff.find(s => s.active && s.phone === ph && ph);
      if (!s || env.hash(String(p.pin || ""), s.salt) !== s.pin) { D.fails[key] = {n: now() - f.t < 9e5 ? f.n + 1 : 1, t: now()}; if (Object.keys(D.fails).length > 2000) D.fails = {}; throw Object.assign(new OpError("Wrong number or PIN", 401), {keep: true}); }
      if (p.app && p.app !== s.role) fail(`This is the ${p.app} app. Your account is for the ${s.role} app.`, 403);
      delete D.fails[key]; return {token: newSession({sid: s.id}), me: pub(s)};
    }],
    logout: [null, (p, me, ctx) => { const h = ctx.token && env.hash(ctx.token, "session"); D.sessions = D.sessions.filter(x => x.h !== h); return {}; }],
    "device.pair": [null, p => {
      const f = D.fails.pair || {n: 0, t: 0}; if (f.n >= 10 && now() - f.t < 9e5) fail("Too many wrong codes. Wait 15 minutes.", 429);
      const x = D.pairing.find(x => x.code === String(p.code || "").toUpperCase().trim() && now() - x.t < 9e5);
      if (!x) { D.fails.pair = {n: now() - f.t < 9e5 ? f.n + 1 : 1, t: now()}; throw Object.assign(new OpError("Wrong or expired code", 401), {keep: true}); }
      D.pairing = D.pairing.filter(y => y !== x); return {token: newSession({device: x.kind, id: env.id(4)}), kind: x.kind};
    }],
    "device.code": [OWNER, p => { if (!DEVICES.includes(p.kind)) fail("Unknown device"); const A = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789", h = env.id(8); let code = ""; for (let i = 0; i < 8; i++) code += A[parseInt(h.substr(i * 2, 2), 16) % 32]; D.pairing.push({code, kind: p.kind, t: now()}); return {code}; }],
    "device.list": [OWNER, () => D.sessions.filter(x => x.device).map(x => ({id: x.id, kind: x.device, t: x.t}))],
    "device.remove": [OWNER, p => { D.sessions = D.sessions.filter(x => !(x.device && x.id === p.id)); return {}; }],

    // ---- people ----
    "staff.list": [[...BOSS, "pos"], () => D.staff.filter(s => s.active).map(pub)],
    "staff.save": [OWNER, (p, me) => {
      const name = str(p.name, 60), ph = phone10(p.phone); if (!name) fail("Name needed"); if (!ph) fail("Enter a 10-digit mobile number");
      if (!STAFF.includes(p.role)) fail("Pick a role"); if (D.staff.some(s => s.active && s.phone === ph && s.id !== p.id)) fail("That number is already used");
      let s = p.id && byId(p.id); if (p.id && !s) fail("Not found", 404);
      if (!s && !p.pin) fail("Set a PIN"); if (p.pin && !(p.role === "owner" ? /^\d{6,12}$/ : /^\d{4,12}$/).test(p.pin)) fail(p.role === "owner" ? "Owner PIN must be at least 6 digits" : "PIN must be at least 4 digits");
      if (s && s.id === me.sid && p.role !== "owner") fail("You can't remove your own owner access");
      if (!s) { s = {id: env.id(6), active: true, duty: {}}; D.staff.push(s); }
      if (s.role && s.role !== p.role) D.sessions = D.sessions.filter(x => x.sid !== s.id);
      Object.assign(s, {name, phone: ph, role: p.role});
      if (p.pin) { s.salt = env.id(8); s.pin = env.hash(p.pin, s.salt); D.sessions = D.sessions.filter(x => x.sid !== s.id || s.id === me.sid); }
      if (p.duty && typeof p.duty === "object") { s.duty = {}; for (let d = 0; d < 7; d++) { const x = p.duty[d]; if (Array.isArray(x) && x.every(y => /^([01]\d|2[0-3]):[0-5]\d$/.test(y)) && x.length === 2) s.duty[d] = x; } }
      return pub(s);
    }],
    "staff.remove": [OWNER, (p, me) => { const s = byId(p.id) || fail("Not found", 404); if (s.id === me.sid) fail("You can't remove yourself"); s.active = false; s.voice = null; D.sessions = D.sessions.filter(x => x.sid !== s.id); return {}; }],

    // ---- voice identity ----
    "voice.enroll": [[...STAFF, "pos"], (p, me) => {
      const id = me.role === "staff" ? me.sid : (p.sid || me.sid), s = byId(id) || fail("Pick a staff member"); if (!p.consent) fail("The staff member has to agree first");
      const v = (Array.isArray(p.voice) ? p.voice : []).map(vec); if (v.length < 2 || v.some(x => !x)) fail("Record the sentences again"); s.voice = v.slice(0, 6); s.voiceAt = now(); return pub(s);
    }],
    "voice.forget": [STAFF, (p, me) => { const s = byId(me.role === "staff" ? me.sid : (p.sid || me.sid)) || fail("Not found", 404); s.voice = null; return pub(s); }],
    "voice.who": [["pos", "partner"], p => { // best match has to clear the bar and beat the next person
      const v = vec(p.voice); if (!v) return {sid: null, score: 0}; const all = D.staff.filter(s => s.active && s.voice && s.voice.length).map(s => ({s, score: s.voice.map(x => cosine(v, x)).sort((a, b) => b - a).slice(0, 2).reduce((a, x, _, l) => a + x / l.length, 0)})).sort((a, b) => b.score - a.score);
      const a = all[0], b = all[1]; if (!a) return {sid: null, score: 0, none: true}; const ok = a.score >= 0.5 && (!b || a.score - b.score >= 0.06); return {sid: ok ? a.s.id : null, name: ok ? a.s.name : "", score: r2(a.score)};
    }],
    "voice.log": [["pos", "partner", ...STAFF], (p, me) => { const a = actor(me, p); D.voicelog.push({t: now(), sid: a.sid, how: a.how, score: r2(num(p.score)), text: str(p.text, 300), at: me.role}); return {}; }],
    "voice.list": [BOSS, p => D.voicelog.slice(-300).reverse().map(v => ({...v, name: nameOf(v.sid)}))],

    // ---- attendance ----
    "att.me": [STAFF, (p, me) => { const s = byId(me.sid), mine = D.attendance.filter(a => a.sid === me.sid).slice(-31).reverse(); return {duty: s.duty || {}, open: mine.find(a => !a.out) || null, list: mine, today: dow(now())}; }],
    "att.in": [STAFF, (p, me) => { if (D.attendance.some(a => a.sid === me.sid && !a.out)) fail("You are already checked in"); const s = byId(me.sid), a = {id: env.id(6), sid: me.sid, in: place(p), out: null}; a.late = late(s, a.in.t); D.attendance.push(a); return a; }],
    "att.out": [STAFF, (p, me) => { const a = D.attendance.find(a => a.sid === me.sid && !a.out) || fail("You are not checked in"); a.out = place(p); a.mins = Math.round((a.out.t - a.in.t) / 6e4); return a; }],
    "att.day": [BOSS, p => { const day = p.day || dayKey(now()), d = new Date(day + "T00:00:00Z").getUTCDay(), today = day === dayKey(now()); return D.staff.filter(s => s.active || D.attendance.some(a => a.sid === s.id && dayKey(a.in.t) === day)).filter(s => s.role !== "owner").map(s => { const list = D.attendance.filter(a => a.sid === s.id && dayKey(a.in.t) === day), duty = (s.duty || {})[d] || null; return {id: s.id, name: s.name, role: s.role, duty, list, missing: !list.length && !!duty && (!today || minOfDay(now()) > +duty[0].slice(0, 2) * 60 + +duty[0].slice(3) + D.settings.grace)}; }); }],

    // ---- cash spent ----
    "exp.add": [[...STAFF, "pos", "partner"], (p, me) => { const a = actor(me, p), amt = num(p.amount), note = str(p.note, 120); if (!(amt > 0) || amt > 1e6) fail("Enter the amount"); if (!note) fail("Say what it was for"); if (me.role === "partner" && !a.sid) fail("I did not recognise a staff voice", 403); return addExpense(a, amt, note, ["cash", "upi", "bank"].includes(p.mode) ? p.mode : "cash", {src: p.src === "voice" ? "voice" : "typed"}); }],
    "exp.list": [[...STAFF, "pos"], (p, me) => { const day = p.day || dayKey(now()); return D.expenses.filter(e => dayKey(e.t) === day && (me.role !== "staff" || e.sid === me.sid)).map(e => ({...e, name: nameOf(e.sid)})).reverse(); }],
    "exp.cancel": [STAFF, (p, me) => { const e = D.expenses.find(e => e.id === p.id) || fail("Not found", 404); if (me.role === "staff" && (e.sid !== me.sid || now() - e.t > 6e5)) fail("Ask the manager to cancel this", 403); e.void = true; e.voidBy = me.sid; return {}; }],

    // ---- goods received ----
    "stock.items": [[...STAFF, "partner"], () => D.hub.ingredients.map(({id, name, unit, aliases, stock, low}) => ({id, name, unit, aliases, stock, low}))],
    "stock.submit": [[...STAFF, "partner"], (p, me) => {
      const a = actor(me, p); if (me.role === "partner" && !a.sid) fail("I did not recognise a staff voice", 403);
      const x = {id: env.id(6), t: now(), sid: a.sid, how: a.how, source: ["photo", "voice", "typed"].includes(p.source) ? p.source : "typed", supplier: str(p.supplier, 80), lines: cleanLines(p.lines), total: Math.max(0, num(p.total)), photo: /^[a-f0-9]{8,64}$/.test(p.photo || "") ? p.photo : "", cash: !!p.cash};
      x.amount = r2(x.lines.reduce((s, l) => s + l.amount, 0)) || x.total; x.checks = checkStock(x); if (!x.lines.length) fail("Add at least one item");
      if (x.cash && !(x.amount > 0)) fail("Enter the amount paid in cash");
      x.status = !x.checks.length && D.settings.autoStock ? "approved" : "review"; D.stock.push(x);
      if (x.cash) x.exp = addExpense(a, x.amount, "Stock: " + x.lines.map(l => l.name).join(", ").slice(0, 100), "cash", {src: x.source, stock: x.id}).id;
      return {id: x.id, status: x.status, checks: x.checks};
    }],
    "stock.list": [[...STAFF, "pos"], (p, me) => D.stock.filter(x => me.role !== "staff" || x.sid === me.sid).slice(-60).reverse().map(x => ({...x, name: nameOf(x.sid)}))],
    "stock.decide": [[...BOSS], (p, me) => { const x = D.stock.find(x => x.id === p.id) || fail("Not found", 404); if (x.status !== "review") fail("Already decided");
      if (p.ok) { const ls = p.lines ? cleanLines(p.lines) : x.lines; if (!ls.some(l => l.ing && l.qty > 0)) fail("Match at least one item to the stock list"); x.lines = ls; x.amount = r2(ls.reduce((s, l) => s + l.amount, 0)) || x.total; x.status = "approved"; const e = D.expenses.find(e => e.id === x.exp); if (e) e.amount = x.amount; }
      else { x.status = "rejected"; x.why = str(p.why, 120); const e = D.expenses.find(e => e.id === x.exp); if (e) { e.void = true; e.voidBy = me.sid; } }
      x.by = me.sid; return {status: x.status}; }],

    // ---- customer orders at the Partner ----
    "partner.menu": [["partner"], () => ({shop: D.hub.shop, menu: D.hub.menu, t: D.hub.t, voices: D.staff.some(s => s.active && s.voice && s.voice.length)})],
    "order.new": [["partner"], p => {
      const lines = []; for (const l of (Array.isArray(p.lines) ? p.lines : []).slice(0, 40)) { const m = D.hub.menu.find(m => m.id === l.mid), q = Math.floor(num(l.qty)); if (!m || !(q > 0) || q > 99) fail("Something in the order is not on the menu"); if (m.off) fail(m.name + " is not available"); lines.push({mid: m.id, name: m.name, price: m.price, gst: m.gst, qty: q}); } // prices always come from the menu
      if (!lines.length) fail("The order is empty"); const par = p.parent && D.porders.find(o => o.id === p.parent);
      const o = {id: env.id(12), no: next("order"), t: now(), lines, total: orderTotal(lines, D.hub.shop.incl), pay: null, customer: null, ref: "BP" + env.id(8).toUpperCase(), status: "waiting", parentNo: par ? par.no : null}; D.porders.push(o); return viewOrder(o);
    }],
    "order.view": [null, p => viewOrder(findOrder(p.id))], // the id is a 96-bit secret printed only on that customer's slip
    "order.cash": [["partner"], p => { const o = findOrder(p.id); if (o.status !== "waiting") fail("This order is already closed"); o.pay = "cash"; return viewOrder(o); }],
    "order.customer": [null, p => { const o = findOrder(p.id); if (o.status !== "waiting") fail("This order is already closed"); const name = str(p.name, 60), ph = phone10(p.phone); if (name.length < 2) fail("Enter your name"); if (!ph) fail("Enter a 10-digit mobile number"); if (!D.hub.shop.upi) fail("Online payment is not set up here. Please pay cash."); o.customer = {name, phone: ph, t: now()}; o.pay = "online"; return viewOrder(o); }],
    "order.mine": [["partner"], () => D.porders.filter(o => dayKey(o.t) === dayKey(now()) && o.status !== "cancelled").slice(-20).map(viewOrder)],
    "order.list": [["pos", ...BOSS], () => D.porders.filter(o => now() - o.t < DAY).map(listOrder).reverse()],
    "order.paid": [["pos", ...BOSS], (p, me) => { const o = findOrder(p.id); if (o.status !== "waiting") fail("This order is already closed"); if (!["cash", "upi"].includes(p.mode)) fail("Cash or UPI?"); if (p.mode === "upi" && !o.customer) fail("Customer has not entered name and number yet"); o.pay = p.mode === "cash" ? "cash" : "online"; o.mode = p.mode; o.status = "paid"; o.paidAt = now(); o.paidBy = me.sid || "pos"; o.token = "P" + next("token"); return listOrder(o); }],
    "order.cancel": [["pos", "partner", ...BOSS], p => { const o = findOrder(p.id); if (o.status !== "waiting") fail("Already paid. Use refund on the bill."); o.status = "cancelled"; return {}; }],
    "order.ready": [["pos"], p => { const o = findOrder(p.id); o.ready = true; return {}; }],

    // ---- the billing screen (one per shop) is the only writer of bills and stock ----
    "hub.push": [["pos"], p => {
      const h = D.hub; h.t = now();
      if (p.shop) h.shop = {name: str(p.shop.name, 80), upi: str(p.shop.upi, 80), incl: !!p.shop.incl};
      if (Array.isArray(p.menu)) h.menu = p.menu.slice(0, 2000).map(m => ({id: str(m.id, 40), name: str(m.name, 80), cat: str(m.cat, 40), price: Math.max(0, num(m.price)), gst: num(m.gst), aliases: str(m.aliases, 200), off: !!m.off, recipe: []}));
      if (Array.isArray(p.ingredients)) h.ingredients = p.ingredients.slice(0, 3000).map(i => ({id: str(i.id, 40), name: str(i.name, 80), unit: str(i.unit, 10), aliases: str(i.aliases, 200), stock: num(i.stock), low: num(i.low), rate: num(i.rate), usual: num(i.usual)}));
      if (p.days) for (const k of Object.keys(p.days)) if (/^\d{4}-\d\d-\d\d$/.test(k)) h.days[k] = p.days[k];
      if (Array.isArray(p.payments)) h.payments = p.payments.slice(0, 300).map(x => ({t: num(x.t), billNo: num(x.billNo)}));
      return {};
    }],
    "hub.pull": [["pos"], () => ({stock: D.stock.filter(x => x.status === "approved").map(x => ({...x, name: nameOf(x.sid)})), orders: D.porders.filter(o => o.status === "paid").map(o => ({...listOrder(o), mode: o.mode, paidAt: o.paidAt})), waiting: D.porders.filter(o => o.status === "waiting").map(listOrder),
      expenses: D.expenses.filter(e => !e.void && now() - e.t < 45 * DAY).map(({id, t, amount, note, mode, sid}) => ({id, t, amount, note, mode, name: nameOf(sid)})), alerts: D.alerts.filter(a => a.status === "new").length, review: D.stock.filter(x => x.status === "review").length, voices: D.staff.filter(s => s.active && s.voice && s.voice.length).length})],
    "hub.ack": [["pos"], p => { for (const id of p.stock || []) { const x = D.stock.find(x => x.id === id); if (x && x.status === "approved") x.status = "added"; } for (const x of p.orders || []) { const o = D.porders.find(o => o.id === x.id); if (o && o.status === "paid") { o.status = "done"; o.billNo = num(x.billNo); } } return {}; }],

    // ---- camera ----
    "cam.sync": [["camera"], () => { const s = D.settings; return {payWindow: s.payWindow, needItem: s.needItem, watching: D.watch.length, shop: D.hub.shop.name, now: now(), payments: D.hub.payments.filter(x => now() - x.t < 36e5).map(x => x.t), hub: D.hub.t}; }],
    "cam.visit": [["camera"], p => { D.visits.push({t: now(), secs: num(p.secs), paid: !!p.paid}); return {}; }],
    "cam.face": [["camera"], p => { const f = vec(p.face); if (!f) return {match: null}; let best = null, sc = 0; for (const w of D.watch) { const c = cosine(f, w.face); if (c > sc) { sc = c; best = w; } } if (!best || sc < D.settings.faceMatch) return {match: null, score: r2(sc)}; const quiet = best.last && now() - best.last < 6e5; if (!quiet) best.last = now(); return {match: best.id, score: r2(sc), quiet: !!quiet}; }],
    "cam.alert": [["camera"], p => {
      if (!["unpaid", "repeat"].includes(p.kind)) fail("Unknown alert"); const clips = (Array.isArray(p.clips) ? p.clips : []).filter(c => /^[a-f0-9]{8,64}$/.test(c)).slice(0, 6); if (!clips.length) fail("An alert needs a video clip");
      const w = p.kind === "repeat" && D.watch.find(w => w.id === p.match); if (p.kind === "repeat" && !w) fail("Not on the watch list");
      const a = {id: env.id(6), t: now(), kind: p.kind, note: str(p.note, 200), clips, face: p.kind === "unpaid" ? vec(p.face) : null, status: "new", seen: {}, first: w ? w.t : null, watch: w ? w.id : null}; D.alerts.push(a); return {id: a.id};
    }],
    "alert.list": [[...STAFF, "pos"], () => D.alerts.slice(-60).reverse().map(alertView)],
    "alert.seen": [STAFF, (p, me) => { const a = D.alerts.find(a => a.id === p.id) || fail("Not found", 404); a.seen[me.sid] = now(); return {}; }],
    "alert.decide": [BOSS, (p, me) => {
      const a = D.alerts.find(a => a.id === p.id) || fail("Not found", 404); if (a.status !== "new") fail("Already decided"); if (!a.seen[me.sid]) fail("Watch the clip first");
      a.by = me.sid; a.decidedAt = now(); a.status = p.ok ? "confirmed" : "dismissed";
      if (p.ok && a.kind === "unpaid" && a.face) D.watch.push({id: env.id(6), alert: a.id, face: a.face, t: a.t, until: now() + D.settings.faceDays * DAY});
      if (!p.ok) { dropClips(a); if (a.kind === "repeat" && p.wrongPerson) D.watch = D.watch.filter(w => w.id !== a.watch); }
      a.face = null; return {status: a.status, watching: D.watch.length};
    }],
    "watch.list": [OWNER, () => D.watch.map(w => ({id: w.id, t: w.t, until: w.until, alert: w.alert}))],
    "watch.remove": [OWNER, p => { D.watch = D.watch.filter(w => w.id !== p.id); return {}; }],

    // ---- reports and settings ----
    report: [BOSS, p => {
      const day = /^\d{4}-\d\d-\d\d$/.test(p.day || "") ? p.day : dayKey(now()), on = t => dayKey(t) === day, h = D.hub.days[day] || {sales: 0, bills: 0, cash: 0, upi: 0, card: 0, credit: 0, refunds: 0, items: [], waste: [], wasteValue: 0};
      const exp = D.expenses.filter(e => !e.void && on(e.t)).map(e => ({...e, name: nameOf(e.sid)})), spent = r2(exp.reduce((a, e) => a + e.amount, 0)), v = D.visits.filter(v => on(v.t));
      return {day, ...h, expenses: exp, spent, left: r2(h.sales - spent), visits: v.length, visitsPaid: v.filter(x => x.paid).length, alerts: D.alerts.filter(a => on(a.t)).length, stock: D.stock.filter(x => on(x.t)).length, hubAt: D.hub.t, review: D.stock.filter(x => x.status === "review").length, newAlerts: D.alerts.filter(a => a.status === "new").length};
    }],
    "set.get": [OWNER, () => ({...D.settings})],
    "set.save": [OWNER, p => { const s = D.settings, lim = (k, a, b) => { if (p[k] != null) s[k] = Math.min(b, Math.max(a, num(p[k]))); }; if (p.lat != null && Math.abs(num(p.lat)) <= 90 && Math.abs(num(p.lng)) <= 180) { s.lat = num(p.lat); s.lng = num(p.lng); } lim("radius", 30, 2000); lim("grace", 0, 120); lim("faceDays", 1, 90); lim("payWindow", 15, 900); if (p.autoStock != null) s.autoStock = !!p.autoStock; if (p.needItem != null) s.needItem = !!p.needItem; return {...s}; }],
  };

  const READ = new Set(["status", "device.list", "staff.list", "voice.who", "voice.list", "att.me", "att.day", "exp.list", "stock.items", "stock.list", "partner.menu", "order.view", "order.mine", "order.list", "hub.pull", "cam.sync", "alert.list", "watch.list", "report", "set.get"]);
  // Who may store or open a file (photos of bills, camera clips)
  const canClip = (ctx, write) => { const r = whoIs(ctx).role; return write ? [...STAFF, "camera"].includes(r) : STAFF.includes(r); };
  function clipFor(ctx, id) { const me = whoIs(ctx); if (!STAFF.includes(me.role)) return false; if (D.alerts.some(a => a.clips.includes(id))) return true; return D.stock.some(x => x.photo === id && (me.role !== "staff" || x.sid === me.sid)); }
  function call(op, p, ctx = {}) {
    const def = Object.prototype.hasOwnProperty.call(ops, op) && ops[op]; if (!def) fail("Unknown request", 404);
    const me = whoIs(ctx); if (def[0] && !def[0].includes(me.role)) fail(me.role === "public" ? "Please sign in" : "Not allowed for " + me.role, me.role === "public" ? 401 : 403);
    const swept = sweep();
    try { const out = def[1](p || {}, me, ctx); if (swept || !READ.has(op)) env.save(D); return out === undefined ? {} : JSON.parse(JSON.stringify(out)); }
    catch (e) { if (e.keep) env.save(D); throw e; }
  }
  return {call, role: ctx => whoIs(ctx).role, canClip, clipFor, data: D};
}

// ---- what we ask Claude (used by the server, or by the browser in the one-device demo) ----
function aiRequest(kind, a) {
  const obj = (props) => ({type: "object", additionalProperties: false, required: Object.keys(props), properties: props}), S = {type: "string"}, N = {type: "number"};
  if (kind === "bill") return {schema: obj({supplier: S, total: N, items: {type: "array", items: obj({name: S, match: S, qty: N, unit: S, amount: N})}}), content: [
    {type: "image", source: {type: "base64", media_type: "image/jpeg", data: a.image}},
    {type: "text", text: `This is a photo of a supplier bill for an Indian restaurant. List every purchased line item.
For each: name as printed, qty as a number, unit (kg, g, l, ml or pcs), and line amount in rupees (0 if not shown).
"match" must be the exact name of the closest item from this stock list, or "" if none fits: ${a.items.map(i => `${i.name} (${i.unit})`).join(", ")}.
Hindi/regional names count (e.g. pyaz = Onion). supplier = shop name on the bill, or "". total = grand total printed on the bill, or 0.`}]};
  if (kind === "command") return {schema: obj({action: {type: "string", enum: ["stock_in", "stock_used", "stock_wasted", "stock_query", "expense", "order", "print_bill", "send_kot", "settle", "today_sales", "scan_bill", "unknown"]}, table: S, pay_mode: {type: "string", enum: ["cash", "upi", "card", ""]}, amount: N, note: S, lines: {type: "array", items: obj({name: S, qty: N, unit: S})}, reply: S}), content: [{type: "text", text:
    `You turn a spoken command from ${a.customer ? "a customer ordering" : "staff"} at an Indian restaurant into a POS action. It may be in Hindi, Marathi, Gujarati, Punjabi, Bengali, Tamil, Telugu, Kannada, Malayalam, English or a mix, in any script.
Stock items (name [unit]): ${a.items.map(i => `${i.name} [${i.unit}]`).join("; ")}
Menu dishes: ${a.menu.join("; ")}
Rules: "name" must be copied exactly from the stock list (for stock actions) or the menu (for orders); use "" if nothing fits. "qty" is a number; "unit" is kg, g, l, ml, pcs or "" (for dishes). "table" is like "T3" for table 3, "TA" for takeaway/parcel, or "" if not said. stock_in = stock received or added, stock_used = used up, stock_wasted = spoiled or thrown away, stock_query = asking how much is left (put the item in lines). expense = money spent (milk, LPG, repairs): put rupees in "amount" and what it was for in "note"; otherwise amount 0 and note "". "reply" = a short confirmation of what you understood, in the same language and script the speaker used.${a.customer ? ' Only "order" or "unknown" are allowed.' : ""}
Spoken: ${a.text}`}]};
  throw new OpError("Unknown request");
}
const api = {createCore, OpError, aiRequest, cosine, metres, orderTotal, phone10, STAFF, DEVICES};
if (typeof module !== "undefined" && module.exports) module.exports = api; else root.BolCore = api;
})(typeof self !== "undefined" ? self : globalThis);
