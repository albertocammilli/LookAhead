(async () => {
  // Mette nel grafico 100.000 solve finte (solo a schermo, i dati non cambiano): serve a misurare
  // il disegno con una sessione enorme. `window.app.refreshChart()` rimette quelle vere.
  const n = 100000;
  const single = new Array(n);
  let level = 20000;
  let seed = 12345;
  const rnd = () => ((seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);
  const dnf = [];
  for (let i = 0; i < n; i++) {
    level += (rnd() - 0.505) * 60;
    if (rnd() < 0.015) {
      single[i] = null;
      dnf.push(i);
    } else single[i] = Math.round(level + (rnd() + rnd() + rnd() - 1.5) * 4000);
  }
  const average = (size) => {
    const out = new Array(n).fill(null);
    let sum = 0;
    let have = 0;
    for (let i = 0; i < n; i++) {
      if (single[i] != null) { sum += single[i]; have++; }
      if (i >= size && single[i - size] != null) { sum -= single[i - size]; have--; }
      if (i >= size - 1 && have > size - 2) out[i] = Math.round(sum / have);
    }
    return out;
  };
  const kinds = window.app.settings.stats_averages.map((size) => `ao${size}`);
  const pb = [];
  let best = Infinity;
  for (let i = 0; i < n; i++) if (single[i] != null && single[i] < best) { best = single[i]; pb.push(i); }
  window.app.chart = { single, averages: kinds.map((kind) => [kind, average(Number(kind.slice(2)))]), dnf, pb, dates: [] };
  window.app.showChart = true;
  await new Promise((r) => setTimeout(r, 1200));
  return "ok " + n;
})()
