const test = require("node:test"), assert = require("node:assert"), {createCore} = require("../src/core.js");
function shop(over = {}) {
  let t = Date.parse("2027-01-04T04:30:00Z"), n = 0, stored = null; const gone = []; // Monday 10:00 in India
  const env = {load: () => stored, save: d => { stored = JSON.parse(JSON.stringify(d)); }, now: () => t, id: b => (++n).toString(16).padStart(b * 2, "0"), hash: (a, s) => "h" + s + a, delClip: id => gone.push(id), setupCode: "abc", ...over};
  const core = createCore(env), as = token => (op, p) => core.call(op, p, {token});
  const owner = as(core.call("owner.create", {name: "Asha", phone: "9876543210", pin: "123456", code: "abc"}).token);
  const dev = kind => as(core.call("device.pair", {code: owner("device.code", {kind}).code}).token);
  const person = (name, phone, role, duty) => { const s = owner("staff.save", {name, phone, role, pin: "4321", duty}); return {id: s.id, call: as(core.call("login", {phone, pin: "4321", app: role}).token)}; };
  const pos = dev("pos"), partner = dev("partner"), camera = dev("camera");
  pos("hub.push", {shop: {name: "Chai", upi: "chai@upi", incl: false}, menu: [{id: "m1", name: "Cold Drink", price: 40, gst: 5}, {id: "m2", name: "Tea", price: 20, gst: 5, off: true}], ingredients: [{id: "i1", name: "Onion", unit: "kg", stock: 5, low: 2, rate: 40, usual: 10}, {id: "i2", name: "Milk", unit: "l", stock: 5, low: 2}]});
  return {core, env, owner, pos, partner, camera, person, as, gone, tick: ms => { t += ms; }, pub: as(null)};
}
const no = (fn, re) => assert.throws(fn, e => re.test(e.message) || assert.fail("got: " + e.message));

test("setup code, roles and lockout", () => {
  const s = shop(); no(() => s.pub("owner.create", {name: "X", phone: "9876543211", pin: "123456", code: "abc"}), /already/); no(() => s.pub("report"), /sign in/);
  const a = s.person("Ravi", "9000000001", "staff"); for (const op of ["report", "staff.list", "set.get", "staff.save", "att.day", "order.list", "alert.decide", "stock.decide", "voice.list"]) no(() => a.call(op, {}), /Not allowed/);
  const m = s.person("Mina", "9000000002", "manager"); m.call("report"); for (const op of ["staff.save", "set.save", "device.code", "watch.list"]) no(() => m.call(op, {}), /Not allowed/);
  no(() => s.pub("login", {phone: "9000000001", pin: "4321", app: "owner"}), /staff app/); no(() => s.partner("order.paid", {}), /Not allowed/); no(() => s.camera("order.list", {}), /Not allowed/);
  for (let i = 0; i < 5; i++) no(() => s.pub("login", {phone: "9000000001", pin: "1"}), /Wrong/); no(() => s.pub("login", {phone: "9000000001", pin: "4321"}), /Too many/);
  assert(!JSON.stringify(s.owner("staff.list")).includes('"pin"')); s.owner("staff.remove", {id: a.id}); no(() => a.call("att.me"), /sign in/);
  no(() => s.pub("__proto__"), /Unknown/); no(() => s.pub("constructor"), /Unknown/);
});
test("customer order: name before UPI link, token only after payment, add-on is separate", () => {
  const s = shop(), o = s.partner("order.new", {lines: [{mid: "m1", qty: 2, price: 1}]}); assert.equal(o.total, 84); assert.equal(o.link, null); assert.equal(o.token, null);
  no(() => s.partner("order.new", {lines: [{mid: "m2", qty: 1}]}), /not available/); no(() => s.pos("order.paid", {id: o.id, mode: "upi"}), /name and number/); no(() => s.pub("order.customer", {id: o.id, name: "Jo", phone: "12"}), /10-digit/);
  const v = s.pub("order.customer", {id: o.id, name: "Jo", phone: "+91 98765 43210"}); assert.match(v.link, /am=84\.00.*tr=BP/); assert(!JSON.stringify(s.pub("order.view", {id: o.id})).includes("98765"));
  assert.equal(s.pos("order.paid", {id: o.id, mode: "upi"}).token, "P1"); no(() => s.pos("order.paid", {id: o.id, mode: "cash"}), /closed/);
  const b = s.partner("order.new", {lines: [{mid: "m1", qty: 1}], parent: o.id}); assert.equal(b.parentNo, o.no); assert.equal(s.pos("order.paid", {id: b.id, mode: "cash"}).token, "P2"); assert.notEqual(o.id, b.id);
  assert.equal(s.pos("hub.pull").orders.length, 2); s.pos("hub.ack", {orders: [{id: o.id, billNo: 7}]}); assert.equal(s.pos("hub.pull").orders.length, 1);
});
test("stock is verified: clean goes in, odd goes to the manager", () => {
  const s = shop(), a = s.person("Ravi", "9000000001", "staff"), m = s.person("Mina", "9000000002", "manager"), sub = (l, x) => a.call("stock.submit", {source: "typed", lines: l, ...x});
  assert.equal(sub([{ing: "i1", qty: 5, amount: 200}]).status, "approved"); assert.match(sub([{ing: "i1", qty: 5, amount: 200}]).checks[0], /already added/); assert.match(sub([{ing: "i1", qty: 50}]).checks[0], /3 times/); assert.match(sub([{ing: "i1", qty: 4, amount: 400}]).checks[0], /last time/);
  const r = sub([{name: "Saffron", qty: 1}], {cash: true, total: 90}); assert.equal(r.status, "review"); assert.equal(a.call("exp.list")[0].amount, 90); no(() => m.call("stock.decide", {id: r.id, ok: true}), /Match/); m.call("stock.decide", {id: r.id, ok: false}); assert.equal(a.call("exp.list")[0].void, true);
  assert.equal(s.pos("hub.pull").stock.length, 1); s.pos("hub.ack", {stock: [s.pos("hub.pull").stock[0].id]}); assert.equal(s.pos("hub.pull").stock.length, 0); no(() => s.partner("stock.submit", {lines: [{ing: "i1", qty: 1}]}), /recognise/);
});
test("attendance: late, distance, India time", () => {
  const s = shop(), a = s.person("Ravi", "9000000001", "staff", {1: ["09:30", "18:00"]}), m = s.person("Mina", "9000000002", "manager"); s.owner("set.save", {lat: 18.52, lng: 73.85, radius: 100});
  const x = a.call("att.in", {lat: 18.5201, lng: 73.85, acc: 10}); assert.equal(x.late, 30); assert.equal(x.in.at, "shop"); no(() => a.call("att.in"), /already/); s.tick(36e5); const y = a.call("att.out", {lat: 18.6, lng: 73.85, acc: 10}); assert.equal(y.mins, 60); assert.equal(y.out.at, "away");
  assert.equal(m.call("att.day").find(z => z.id === a.id).list.length, 1); assert.equal(m.call("att.day").find(z => z.id === m.id).missing, false);
});
test("voice identity needs consent and a clear winner", () => {
  const s = shop(), a = s.person("Ravi", "9000000001", "staff"), b = s.person("Mina", "9000000002", "manager"), v = k => Array.from({length: 64}, (_, i) => (i % 4 === k ? 1 : 0.01));
  no(() => a.call("voice.enroll", {voice: [v(0), v(0)]}), /agree/); a.call("voice.enroll", {voice: [v(0), v(0)], consent: true, sid: b.id}); b.call("voice.enroll", {voice: [v(1), v(1)], consent: true});
  assert.equal(s.partner("voice.who", {voice: v(0)}).sid, a.id); assert.equal(s.partner("voice.who", {voice: v(2)}).sid, null); assert.equal(s.partner("voice.who", {voice: v(0).map((x, i) => x + v(1)[i])}).sid, null);
  s.partner("exp.add", {sid: a.id, how: "voice", amount: 200, note: "milk"}); no(() => s.partner("exp.add", {amount: 5, note: "x"}), /recognise/); assert.equal(b.call("report").spent, 200);
});
test("camera: clip first, then decision; faces kept only after confirmation and only for a while", () => {
  const s = shop(), m = s.person("Mina", "9000000002", "manager"), a = s.person("Ravi", "9000000001", "staff"), f = k => Array.from({length: 64}, (_, i) => (i % 4 === k ? 1 : 0.01)), clip = "aaaaaaaa01";
  no(() => s.camera("cam.alert", {kind: "unpaid", clips: []}), /clip/); const {id} = s.camera("cam.alert", {kind: "unpaid", clips: [clip], face: f(0)}); assert.equal(s.camera("cam.face", {face: f(0)}).match, null);
  assert(!JSON.stringify(a.call("alert.list")).includes("0.01")); no(() => m.call("alert.decide", {id, ok: true}), /Watch the clip/); m.call("alert.seen", {id}); m.call("alert.decide", {id, ok: true});
  const hit = s.camera("cam.face", {face: f(0)}); assert(hit.match && !hit.quiet); assert.equal(s.camera("cam.face", {face: f(0)}).quiet, true); assert.equal(s.camera("cam.face", {face: f(1)}).match, null); s.camera("cam.alert", {kind: "repeat", clips: ["bbbbbbbb01"], match: hit.match});
  const d = s.camera("cam.alert", {kind: "unpaid", clips: ["cccccccc01"], face: f(2)}).id; m.call("alert.seen", {id: d}); m.call("alert.decide", {id: d, ok: false}); assert(s.gone.includes("cccccccc01")); assert.equal(s.camera("cam.face", {face: f(2)}).match, null);
  s.tick(31 * 864e5); assert.equal(s.camera("cam.face", {face: f(0)}).match, null); assert(s.gone.includes(clip)); assert(!s.core.data.alerts.some(x => x.face)); assert.equal(s.core.data.watch.length, 0);
});
