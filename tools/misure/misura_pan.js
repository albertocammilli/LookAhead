(async () => {
  // Fotogrammi del grafico grande mentre si ingrandisce con la rotella e si trascina.
  const frame = () => new Promise((r) => requestAnimationFrame(r));
  const stat = (list) => {
    const s = [...list].sort((p, q) => p - q);
    return { median: +s[Math.floor(s.length / 2)].toFixed(1), p95: +s[Math.floor(s.length * 0.95)].toFixed(1), max: +s[s.length - 1].toFixed(1) };
  };
  if (!document.querySelector("dialog canvas")) {
    window.app.showChart = true;
    await new Promise((r) => setTimeout(r, 900));
  }
  const canvas = document.querySelector("dialog canvas");
  const box = canvas.getBoundingClientRect();
  const out = { canvas: [Math.round(box.width), Math.round(box.height)] };
  const cx = box.left + box.width / 2;
  const cy = box.top + box.height / 2;
  const run = async (count, each) => {
    const frames = [];
    await frame();
    let last = performance.now();
    for (let i = 0; i < count; i++) {
      each(i);
      await frame();
      const now = performance.now();
      frames.push(now - last);
      last = now;
    }
    return stat(frames);
  };
  // rotella: dentro e fuori
  out.zoom = await run(60, (i) => canvas.dispatchEvent(new WheelEvent("wheel", { clientX: cx + (i % 7) * 20, clientY: cy, deltaY: i % 12 < 6 ? -100 : 100, bubbles: true, cancelable: true })));
  // tutto a schermo: il caso più pesante da ridisegnare
  canvas.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
  await new Promise((r) => setTimeout(r, 500));
  for (let i = 0; i < 3; i++) canvas.dispatchEvent(new WheelEvent("wheel", { clientX: cx, clientY: cy, deltaY: -100, bubbles: true, cancelable: true }));
  await frame();
  try {
    canvas.dispatchEvent(new PointerEvent("pointerdown", { clientX: cx, clientY: cy, button: 0, pointerId: 1, bubbles: true }));
  } catch (e) {
    out.down = String(e);
  }
  out.pan = await run(90, (i) => canvas.dispatchEvent(new PointerEvent("pointermove", { clientX: cx + Math.sin(i / 14) * 300, clientY: cy, pointerId: 1, bubbles: true })));
  canvas.dispatchEvent(new PointerEvent("pointerup", { clientX: cx + 400, clientY: cy, pointerId: 1, bubbles: true }));
  canvas.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
  await new Promise((r) => setTimeout(r, 500));
  out.hover = await run(90, (i) => canvas.dispatchEvent(new PointerEvent("pointermove", { clientX: box.left + 80 + ((box.width - 120) * i) / 90, clientY: cy, bubbles: true })));
  out.idle = await run(40, () => {});
  return JSON.stringify(out);
})()
