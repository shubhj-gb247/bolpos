// Talks to the shared core: over the network when this page comes from a BolPOS server, otherwise inside this browser (demo on one device).
const BP = (() => {
  const LS = "bolpos_core"; let mode = "local", kind = "", tokenKey = "";
  const hex = n => [...crypto.getRandomValues(new Uint8Array(n))].map(b => b.toString(16).padStart(2, "0")).join("");
  const get = k => { try { return localStorage.getItem(k); } catch (e) { return null; } }, put = (k, v) => { try { v == null ? localStorage.removeItem(k) : localStorage.setItem(k, v); } catch (e) {} };
  // Demo mode only: keeps PINs from being readable at a glance. Real protection needs the server, which uses scrypt.
  const weak = (t, s) => { let a = 0x811c9dc5, b = 5381; for (const c of s + "|" + t) { a = Math.imul(a ^ c.charCodeAt(0), 16777619); b = Math.imul(b, 33) ^ c.charCodeAt(0); } return (a >>> 0).toString(16) + (b >>> 0).toString(16); };
  const localCore = () => BolCore.createCore({local: true, load: () => { try { return JSON.parse(get(LS)); } catch (e) { return null; } }, save: d => { try { localStorage.setItem(LS, JSON.stringify(d)); } catch (e) { throw new Error("This browser's storage is full"); } }, now: () => Date.now(), id: hex, hash: weak, delClip: id => idb("readwrite", s => s.delete(id)).catch(() => {})});
  function idb(m, fn) { return new Promise((res, rej) => { const r = indexedDB.open("bolpos_clips", 1); r.onupgradeneeded = () => r.result.createObjectStore("c"); r.onerror = () => rej(r.error); r.onsuccess = () => { const t = r.result.transaction("c", m), q = fn(t.objectStore("c")); t.oncomplete = () => { r.result.close(); res(q && q.result); }; t.onerror = () => rej(t.error); }; }); }
  const token = () => get(tokenKey), setToken = t => put(tokenKey, t);
  async function init(k) {
    kind = k;
    try { const r = await fetch("api/ping", {cache: "no-store"}); const j = r.ok && await r.json(); if (j && j.bolpos) mode = "server"; } catch (e) {}
    tokenKey = "bolpos_token_" + mode + "_" + k; return mode;
  }
  async function api(op, p = {}) {
    if (mode === "local") return localCore().call(op, p, {token: token(), dev: kind});
    let r; try { r = await fetch("api/op", {method: "POST", headers: {"content-type": "application/json", ...(token() ? {authorization: "Bearer " + token()} : {})}, body: JSON.stringify({op, p})}); } catch (e) { throw Object.assign(new Error("No connection to the server"), {offline: true}); }
    const j = await r.json().catch(() => ({})); if (!r.ok) throw Object.assign(new Error(j.error || "Server error " + r.status), {code: r.status}); return j;
  }
  async function putClip(blob) {
    if (mode === "local") { const id = hex(12); await idb("readwrite", s => s.put(blob, id)); return id; }
    const r = await fetch("api/clip", {method: "POST", headers: {"content-type": blob.type || "application/octet-stream", authorization: "Bearer " + token()}, body: blob}); const j = await r.json().catch(() => ({})); if (!r.ok) throw new Error(j.error || "Upload failed"); return j.id;
  }
  async function getClip(id) {
    if (mode === "local") { const b = await idb("readonly", s => s.get(id)); if (!b) throw new Error("Clip not found"); return URL.createObjectURL(b); }
    const r = await fetch("api/clip/" + id, {headers: {authorization: "Bearer " + token()}}); if (!r.ok) throw new Error("Clip not found"); return URL.createObjectURL(await r.blob());
  }
  // Reading bills and understanding other languages. On a server the key stays on the server.
  const aiKey = () => { try { return JSON.parse(get("bolpos_v1")).settings.key || ""; } catch (e) { return ""; } };
  const aiReady = () => mode === "server" ? BP.serverAI : !!aiKey();
  async function ai(what, a) {
    if (mode === "server") { const r = await fetch("api/ai", {method: "POST", headers: {"content-type": "application/json", authorization: "Bearer " + token()}, body: JSON.stringify({kind: what, a})}); const j = await r.json().catch(() => ({})); if (!r.ok) throw new Error(j.error || "Could not reach the assistant"); return j; }
    if (!aiKey()) throw new Error("Add your Claude API key in the billing screen's Settings first");
    const q = BolCore.aiRequest(what, a);
    const r = await fetch("https://api.anthropic.com/v1/messages", {method: "POST", headers: {"content-type": "application/json", "x-api-key": aiKey(), "anthropic-version": "2026-10-21", "anthropic-dangerous-direct-browser-access": "true"},
      body: JSON.stringify({model: "claude-opus-5-5", max_tokens: 8000, output_config: {effort: "low", format: {type: "json_schema", schema: q.schema}}, messages: [{role: "user", content: q.content}]})});
    const j = await r.json(); if (!r.ok) throw new Error((j.error && j.error.message) || "HTTP " + r.status); if (j.stop_reason !== "end_turn") throw new Error("could not finish reading");
    return JSON.parse((j.content || []).filter(c => c.type === "text").map(c => c.text).join(""));
  }
  function shrink(file, max = 1600) {
    return new Promise((res, rej) => { const img = new Image(); img.onerror = () => rej(new Error("That is not a photo")); img.onload = () => { const k = Math.min(1, max / Math.max(img.width, img.height)), c = document.createElement("canvas"); c.width = Math.round(img.width * k); c.height = Math.round(img.height * k); c.getContext("2d").drawImage(img, 0, 0, c.width, c.height); URL.revokeObjectURL(img.src); c.toBlob(b => res(b), "image/jpeg", 0.85); }; img.src = URL.createObjectURL(file); });
  }
  const b64 = blob => new Promise(res => { const f = new FileReader(); f.onload = () => res(f.result.split(",")[1]); f.readAsDataURL(blob); });
  function here() { return new Promise(res => { if (!navigator.geolocation) return res({}); navigator.geolocation.getCurrentPosition(p => res({lat: p.coords.latitude, lng: p.coords.longitude, acc: p.coords.accuracy}), () => res({}), {enableHighAccuracy: true, timeout: 12000, maximumAge: 15000}); }); }

  // ---- speech to text ----
  const SR = () => window.SpeechRecognition || window.webkitSpeechRecognition;
  // Android Chrome repeats the whole sentence in each new result: keep the longest, don't append
  function join(results) { const parts = []; for (const r of results) { const t = r[0].transcript.trim(); if (!t) continue; const prev = parts[parts.length - 1]; if (prev && t.toLowerCase().startsWith(prev.toLowerCase())) parts[parts.length - 1] = t; else if (prev && prev.toLowerCase().startsWith(t.toLowerCase())) continue; else parts.push(t); } return parts.join(" "); }
  // one spoken sentence; stops after a pause. Returns a stop() function.
  function listen({lang, onPart, onEnd, first = 7000, gap = 2200}) {
    const R = SR(); if (!R) { onEnd("", "nospeech"); return () => {}; }
    const rec = new R(); rec.lang = lang || "hi-IN"; rec.interimResults = true; rec.continuous = true; let text = "", err = "", q; const arm = ms => { clearTimeout(q); q = setTimeout(() => rec.stop(), ms); };
    rec.onstart = () => arm(first); rec.onresult = e => { text = join(e.results); onPart && onPart(text); arm(gap); }; rec.onerror = e => { if (e.error !== "no-speech" && e.error !== "aborted") err = e.error; }; rec.onend = () => { clearTimeout(q); onEnd(text.trim(), err); };
    try { rec.start(); } catch (e) { onEnd("", "busy"); } return () => { try { rec.stop(); } catch (e) {} };
  }
  let talking = 0; const quiet = [];
  function say(text, lang = "hi-IN") { return new Promise(res => { let done = false; const end = () => { if (!done) { done = true; talking--; res(); } }; talking++; try { const u = new SpeechSynthesisUtterance(text); u.lang = lang; const v = speechSynthesis.getVoices().find(v => v.lang.replace("_", "-") === lang); if (v) u.voice = v; u.onend = u.onerror = end; speechSynthesis.cancel(); speechSynthesis.speak(u); setTimeout(end, 1500 + text.length * 110); } catch (e) { end(); } }); }

  // ---- who is speaking: CAM++ speaker model, runs on the device ----
  const MODELS = () => mode === "server" && BP.localModels ? {wasm: "models/speaker-embedding.wasm", spk: "models/campplus.onnx"} : {wasm: "https://cdn.jsdelivr.net/npm/@sherpaw/speaker-identification@0.3.0/dist/prebuilt/speaker-embedding.wasm", spk: "https://huggingface.co/moeru-ai/sherpaw-campplus-zh-en-advanced/resolve/5fc23543ac94200ae77514cf1c40596c5d70f6e8/install/bin/wasm/preload.data"};
  let ext = null;
  async function cached(url) { try { const c = await caches.open("bolpos-models"); let r = await c.match(url); if (!r) { r = await fetch(url); if (!r.ok) throw new Error("model " + r.status); await c.put(url, r.clone()); } return new Uint8Array(await r.arrayBuffer()); } catch (e) { const r = await fetch(url); if (!r.ok) throw new Error("Could not load the voice model"); return new Uint8Array(await r.arrayBuffer()); } }
  const voiceModel = () => ext || (ext = (async () => { const u = MODELS(), [m, wasm, spk] = await Promise.all([import("./vendor/speaker.mjs"), cached(u.wasm), cached(u.spk)]); return m.makeExtractor(wasm, spk); })().catch(e => { ext = null; throw e; }));
  // keeps only the parts of a recording where someone speaks
  function trim(x, rate) { const n = Math.round(rate * 0.03), e = []; for (let i = 0; i + n <= x.length; i += n) { let s = 0; for (let j = i; j < i + n; j++) s += x[j] * x[j]; e.push(Math.sqrt(s / n)); } const top = [...e].sort((a, b) => b - a)[Math.floor(e.length * 0.1)] || 0, out = new Float32Array(x.length); let k = 0; e.forEach((v, i) => { if (v > Math.max(0.004, top * 0.12)) { out.set(x.subarray(i * n, i * n + n), k); k += n; } }); return out.slice(0, k); }
  async function embed(samples, rate) { const x = trim(samples, rate); if (x.length < rate * 1) return null; return Array.from((await voiceModel()).extract(x, rate)); }
  // records microphone sound next to speech recognition (some Android phones allow only one of the two)
  async function record() {
    const stream = await navigator.mediaDevices.getUserMedia({audio: {echoCancellation: true, noiseSuppression: false, autoGainControl: true}}), ctx = new AudioContext(), src = ctx.createMediaStreamSource(stream), node = ctx.createScriptProcessor(4096, 1, 1), mute = ctx.createGain(); mute.gain.value = 0; let buf = [], len = 0; const max = ctx.sampleRate * 20;
    node.onaudioprocess = e => { const d = new Float32Array(e.inputBuffer.getChannelData(0)); buf.push(d); len += d.length; while (len - buf[0].length > max) len -= buf.shift().length; }; src.connect(node); node.connect(mute); mute.connect(ctx.destination);
    const take = () => { const o = new Float32Array(len); let k = 0; for (const b of buf) { o.set(b, k); k += b.length; } return o; };
    return {rate: ctx.sampleRate, clear: () => { buf = []; len = 0; }, take, stop: () => { const o = take(); stream.getTracks().forEach(t => t.stop()); ctx.close(); return o; }};
  }
  async function who(samples, rate) { const v = await embed(samples, rate); return v ? api("voice.who", {voice: v}) : {sid: null, score: 0}; }
  return {init, api, ai, aiReady, serverAI: false, localModels: false, putClip, getClip, shrink, b64, here, listen, join, SR, say, talking: () => talking > 0, voiceModel, embed, record, who, token, setToken, get mode() { return mode; }};
})();
