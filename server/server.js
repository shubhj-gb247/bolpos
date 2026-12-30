// BolPOS server. Runs on the Partner device itself or on any small cloud machine: node server/server.js
"use strict";
const http = require("http"), fs = require("fs"), path = require("path"), crypto = require("crypto"), {spawn} = require("child_process");
const {createCore, aiRequest} = require("../src/core.js");
const ROOT = path.join(__dirname, ".."), DATA = path.resolve(process.env.DATA_DIR || path.join(ROOT, "data")), CLIPS = path.join(DATA, "clips"), DB = path.join(DATA, "bolpos.json"), MODELS = path.resolve(process.env.MODEL_DIR || path.join(ROOT, "models"));
const PORT = +(process.env.PORT || 8080), HOST = process.env.HOST || "0.0.0.0", AI_DAILY = +(process.env.AI_DAILY || 500);
fs.mkdirSync(CLIPS, {recursive: true, mode: 0o700});
const read = f => { try { return JSON.parse(fs.readFileSync(f, "utf8")); } catch (e) { if (e.code === "ENOENT") return null; throw e; } };
const saved = read(DB); // a damaged file stops the server instead of starting empty
function save(d) { const tmp = DB + ".tmp", fd = fs.openSync(tmp, "w", 0o600); fs.writeSync(fd, JSON.stringify(d)); fs.fsyncSync(fd); fs.closeSync(fd); fs.renameSync(tmp, DB); }
const hasOwner = saved && saved.staff && saved.staff.some(s => s.role === "owner" && s.active);
const setupCode = hasOwner ? null : (process.env.SETUP_CODE || crypto.randomBytes(4).toString("hex"));
const clipPath = id => path.join(CLIPS, id);
const core = createCore({load: () => saved, save, now: () => Date.now(), id: n => crypto.randomBytes(n).toString("hex"), setupCode,
  // login tokens are long random strings, so a fast hash is enough; PINs are short, so they get scrypt
  hash: (t, salt) => salt === "session" ? crypto.createHash("sha256").update(t).digest("hex") : crypto.scryptSync(t, salt, 32).toString("hex"),
  delClip: id => { if (/^[a-f0-9]{8,64}$/.test(id)) fs.rm(clipPath(id), {force: true}, () => {}); }});
// uploads that never got attached to a bill or an alert are removed after a day
setInterval(() => { const used = new Set([...core.data.alerts.flatMap(a => a.clips), ...core.data.stock.map(x => x.photo)]); for (const f of fs.readdirSync(CLIPS)) { const p = clipPath(f); if (!used.has(f.replace(/\.type$/, "")) && Date.now() - fs.statSync(p).mtimeMs > 864e5) fs.rmSync(p, {force: true}); } }, 36e5).unref();

let claude = null; const aiOn = () => !!(process.env.ANTHROPIC_API_KEY || process.env.ANTHROPIC_AUTH_TOKEN); const used = {day: "", n: 0};
async function ask(kind, a) {
  const day = new Date().toISOString().slice(0, 10); if (used.day !== day) { used.day = day; used.n = 0; } if (used.n >= AI_DAILY) throw Object.assign(new Error("Today's AI limit is used up"), {code: 429}); used.n++;
  if (!claude) { const m = require("@anthropic-ai/sdk"); claude = new (m.default || m)(); }
  const items = core.data.hub.ingredients, menu = core.data.hub.menu.map(m => m.name);
  const q = aiRequest(kind, kind === "bill" ? {image: String(a.image || ""), items} : {text: String(a.text || "").slice(0, 600), customer: !!a.customer, items: a.customer ? [] : items, menu});
  const r = await claude.beta.messages.create({model: process.env.AI_MODEL || "claude-opus-5-6", max_tokens: 8000, betas: ["server-side-fallback-2026-07-01"], fallbacks: "default", output_config: {effort: "low", format: {type: "json_schema", schema: q.schema}}, messages: [{role: "user", content: q.content}]});
  if (r.stop_reason !== "end_turn") throw Object.assign(new Error("Could not read that. Please type it."), {code: 422});
  return JSON.parse(r.content.filter(c => c.type === "text").map(c => c.text).join(""));
}

// CCTV: ffmpeg turns the camera's RTSP stream into MJPEG that the camera page can draw. One ffmpeg serves all viewers.
let cam = null; const viewers = new Set();
function camera(res) {
  res.writeHead(200, {"content-type": "multipart/x-mixed-replace; boundary=ffmpeg", "cache-control": "no-store"}); viewers.add(res);
  res.on("close", () => { viewers.delete(res); if (!viewers.size && cam) { cam.kill(); cam = null; } });
  if (cam) return; const url = process.env.CAMERA_URL;
  cam = spawn("ffmpeg", ["-loglevel", "error", ...(url.startsWith("rtsp") ? ["-rtsp_transport", "tcp"] : ["-re", "-stream_loop", "-1"]), "-i", url, "-an", "-vf", "fps=8,scale=960:-2", "-q:v", "6", "-f", "mpjpeg", "-"], {stdio: ["ignore", "pipe", "pipe"]}); const me = cam;
  cam.stdout.on("data", b => { for (const v of viewers) if (v.writableLength < 4e6) v.write(b); }); cam.stderr.on("data", b => console.error("camera:", String(b).trim().replace(/\/\/[^@\s]*@/g, "//")));
  const end = () => { if (cam === me) { cam = null; for (const v of viewers) v.end(); viewers.clear(); } }; cam.on("error", e => { console.error("camera:", e.code === "ENOENT" ? "ffmpeg is not installed" : e.message); end(); }); cam.on("exit", end);
}

const TYPES = {".html": "text/html; charset=utf-8", ".js": "text/javascript", ".mjs": "text/javascript", ".json": "application/json", ".webmanifest": "application/manifest+json", ".svg": "image/svg+xml", ".wasm": "application/wasm", ".bin": "application/octet-stream", ".onnx": "application/octet-stream"};
const PAGES = new Set(["index.html", "partner.html", "pay.html", "staff.html", "manager.html", "owner.html", "camera.html", "sw.js", "icon.svg", "staff.webmanifest", "manager.webmanifest", "owner.webmanifest", "partner.webmanifest"]);
const body = (req, max) => new Promise((res, rej) => { const b = []; let n = 0; req.on("data", c => { n += c.length; if (n > max) { rej(Object.assign(new Error("File is too big"), {code: 413})); req.destroy(); } else b.push(c); }); req.on("end", () => res(Buffer.concat(b))); req.on("error", rej); });
const json = (res, code, o) => { res.writeHead(code, {"content-type": "application/json", "cache-control": "no-store"}); res.end(JSON.stringify(o)); };
const server = http.createServer(async (req, res) => {
  const ctx = {token: (req.headers.authorization || "").replace(/^Bearer /, "") || null};
  res.setHeader("x-content-type-options", "nosniff"); res.setHeader("referrer-policy", "no-referrer"); res.setHeader("x-frame-options", "DENY");
  try {
    const u = new URL(req.url, "http://x"), p = decodeURIComponent(u.pathname);
    if (p === "/api/ping") return json(res, 200, {bolpos: true, ai: aiOn(), camera: !!process.env.CAMERA_URL, models: fs.existsSync(path.join(MODELS, "campplus.onnx")), camModels: fs.existsSync(path.join(MODELS, "human", "faceres.json"))});
    if (p === "/api/op" && req.method === "POST") { const q = JSON.parse(await body(req, 4e6)); return json(res, 200, core.call(String(q.op), q.p, ctx)); }
    if (p === "/api/ai" && req.method === "POST") {
      const q = JSON.parse(await body(req, 12e6)), role = core.role(ctx), ok = q.kind === "bill" ? ["staff", "manager", "owner", "pos"] : ["staff", "manager", "owner", "pos", "partner"]; if (!ok.includes(role)) return json(res, 401, {error: "Please sign in"});
      if (!aiOn()) return json(res, 503, {error: "AI is not set up on this server. Please type it."}); if (role === "partner") q.a = {...q.a, customer: true}; return json(res, 200, await ask(q.kind === "bill" ? "bill" : "command", q.a || {}));
    }
    if (p === "/api/clip" && req.method === "POST") {
      if (!core.canClip(ctx, true)) return json(res, 401, {error: "Please sign in"}); const type = String(req.headers["content-type"] || "").split(";")[0]; if (!["video/webm", "video/mp4", "image/jpeg"].includes(type)) return json(res, 415, {error: "Only photos and clips"});
      const b = await body(req, 25e6), id = crypto.randomBytes(12).toString("hex"); await fs.promises.writeFile(clipPath(id), b, {mode: 0o600}); await fs.promises.writeFile(clipPath(id) + ".type", type, {mode: 0o600}); return json(res, 200, {id});
    }
    if (p.startsWith("/api/clip/")) { const id = p.slice(10); if (!/^[a-f0-9]{24}$/.test(id) || !core.clipFor(ctx, id) || !fs.existsSync(clipPath(id))) return json(res, 404, {error: "Not found"}); res.writeHead(200, {"content-type": fs.readFileSync(clipPath(id) + ".type", "utf8"), "cache-control": "private, no-store"}); return fs.createReadStream(clipPath(id)).pipe(res); }
    if (p === "/api/camera") { if (core.role({token: u.searchParams.get("t")}) !== "camera") return json(res, 401, {error: "Pair this camera first"}); if (!process.env.CAMERA_URL) return json(res, 404, {error: "No CCTV camera set"}); return camera(res); }
    if (req.method !== "GET" && req.method !== "HEAD") return json(res, 405, {error: "Not allowed"});
    let f = null; const name = p === "/" ? "index.html" : p.slice(1);
    if (PAGES.has(name)) f = path.join(ROOT, name); else for (const [pre, dir] of [["vendor/", path.join(ROOT, "vendor")], ["models/", MODELS]]) if (name.startsWith(pre)) { const x = path.resolve(dir, name.slice(pre.length)); if (x.startsWith(dir + path.sep)) f = x; }
    if (!f || !fs.existsSync(f) || !fs.statSync(f).isFile()) return json(res, 404, {error: "Not found"});
    res.writeHead(200, {"content-type": TYPES[path.extname(f)] || "application/octet-stream", "cache-control": name.startsWith("models/") ? "public, max-age=604800" : "no-cache"}); if (req.method === "HEAD") return res.end(); fs.createReadStream(f).pipe(res);
  } catch (e) { const code = e.code >= 400 && e.code < 600 ? e.code : e instanceof SyntaxError || e instanceof URIError ? 400 : 500; if (code === 500) console.error(e); if (!res.headersSent) json(res, code, {error: code === 500 ? "Something went wrong on the server" : code === 400 && !(e.name === "Error") ? "Bad request" : e.message}); }
});
server.listen(PORT, HOST, () => { console.log(`BolPOS is running on http://localhost:${server.address().port}`); if (setupCode) console.log(`First start: open /owner.html and enter setup code ${setupCode}`); if (!aiOn()) console.log("ANTHROPIC_API_KEY is not set: bill photos and other languages are off."); });
