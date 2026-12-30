const $ = s => document.querySelector(s);
const esc = s => String(s ?? "").replace(/[&<>"']/g, c => ({"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"}[c]));
const rs = n => (n < 0 ? "−₹" : "₹") + Math.abs(Math.round((n || 0) * 100) / 100).toLocaleString("en-IN", {maximumFractionDigits: 2});
const fmtQty = n => String(Math.round(n * 1000) / 1000);
const timeStr = t => new Date(t).toLocaleTimeString("en-IN", {hour: "2-digit", minute: "2-digit"});
const dayStr = t => new Date(t).toLocaleDateString("en-IN", {day: "2-digit", month: "short"});
const dayKey = t => { const d = new Date(t); return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0"); };
function toast(m, ms = 3000) { const t = $("#toast"); t.textContent = m; t.style.display = "block"; clearTimeout(toast.h); toast.h = setTimeout(() => t.style.display = "none", ms); }
function openOv(h) { $("#ovBox").innerHTML = h; $("#ov").classList.add("on"); }
function closeOv() { $("#ov").classList.remove("on"); $("#ovBox").innerHTML = ""; }
const qrImg = (text, cell = 6) => { const q = qrcode(0, "M"); q.addData(text); q.make(); return q.createDataURL(cell, 8); };
const guard = fn => async (...a) => { try { return await fn(...a); } catch (e) { toast(e.message, 4500); } };
// A screen (billing, Partner, camera) is paired once with a code made in the owner app.
function pairScreen(name) { return new Promise(res => { openOv(`<h2>Pair this ${esc(name)}</h2><p class="mute">Open the owner app, go to Settings, press "Add a device" and pick ${esc(name)}. Type the code here.</p><input id="pairCode" autocomplete="off" autocapitalize="characters" style="width:100%;font-size:24px;letter-spacing:4px" maxlength="8"><p id="pairErr" style="color:var(--bad)"></p><button class="p wide" id="pairGo">Pair</button>`); $("#pairGo").onclick = async () => { try { const r = await BP.api("device.pair", {code: $("#pairCode").value}); BP.setToken(r.token); closeOv(); res(); } catch (e) { $("#pairErr").textContent = e.message; } }; }); }
async function startDevice(kind, name) {
  await BP.init(kind);
  if (BP.mode === "server") { const p = await (await fetch("api/ping")).json(); BP.serverAI = p.ai; BP.localModels = p.models; BP.camModels = p.camModels; BP.cctv = p.camera; const s = await BP.api("status"); if (s.role !== kind) await pairScreen(name); }
}
