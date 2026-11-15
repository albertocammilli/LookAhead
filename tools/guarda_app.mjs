// Guarda e pilota la nuova app mentre gira, senza toccare mouse e tastiera del PC.
//
// L'app va avviata con la porta di debug della WebView aperta (PowerShell, da lookahead/app):
//   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=9223"; pnpm tauri dev
//
// Uso: node tools/guarda_app.mjs <comando> [argomenti] ...   (più comandi di fila, separati da "--")
//   foto <file.png> [selettore]   schermata della finestra, o del solo elemento
//   js <espressione>           valuta JavaScript nella pagina e stampa il risultato
//   tasto <giù|su|premi> <t>   tasto vero (Space, Escape, Enter, a, F...)
//   scrivi <testo>             inserisce testo nel campo attivo
//   clic <selettore CSS>       clic al centro del primo elemento
//   attesa <ms>                aspetta
//   misura <larghezza> <altezza>   finge una finestra di quella misura (0 0 = torna normale)
//   ricarica                   ricarica la pagina

import { writeFileSync } from "node:fs";

const PORT = process.env.LOOKAHEAD_DEBUG_PORT ?? "9223";

async function connect() {
  const pages = await (await fetch(`http://127.0.0.1:${PORT}/json`)).json();
  const page = pages.find((p) => p.type === "page" && !p.url.startsWith("devtools://"));
  if (!page) throw new Error("nessuna pagina: l'app è avviata con la porta di debug?");
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((ok, no) => {
    socket.onopen = ok;
    socket.onerror = () => no(new Error("collegamento rifiutato"));
  });
  let next = 1;
  const waiting = new Map();
  socket.onmessage = (event) => {
    const message = JSON.parse(event.data);
    const entry = waiting.get(message.id);
    if (!entry) return;
    waiting.delete(message.id);
    if (message.error) entry.no(new Error(message.error.message));
    else entry.ok(message.result);
  };
  const send = (method, params = {}) =>
    new Promise((ok, no) => {
      const id = next++;
      waiting.set(id, { ok, no });
      socket.send(JSON.stringify({ id, method, params }));
    });
  return { send, close: () => socket.close() };
}

const KEYS = {
  Space: { key: " ", code: "Space", keyCode: 32, text: " " },
  Escape: { key: "Escape", code: "Escape", keyCode: 27 },
  Enter: { key: "Enter", code: "Enter", keyCode: 13, text: "\r" },
  Tab: { key: "Tab", code: "Tab", keyCode: 9 },
  Backspace: { key: "Backspace", code: "Backspace", keyCode: 8 },
  ArrowLeft: { key: "ArrowLeft", code: "ArrowLeft", keyCode: 37 },
  ArrowRight: { key: "ArrowRight", code: "ArrowRight", keyCode: 39 },
  ArrowUp: { key: "ArrowUp", code: "ArrowUp", keyCode: 38 },
  ArrowDown: { key: "ArrowDown", code: "ArrowDown", keyCode: 40 },
};

function keyInfo(name) {
  let modifiers = 0;
  const parts = name.split("+");
  const last = parts.pop();
  for (const part of parts) modifiers |= { alt: 1, ctrl: 2, meta: 4, shift: 8 }[part.toLowerCase()] ?? 0;
  if (KEYS[last]) return { ...KEYS[last], modifiers };
  const upper = last.toUpperCase();
  const info = { key: last, code: /[A-Z]/.test(upper) ? `Key${upper}` : `Digit${last}`, keyCode: upper.charCodeAt(0), modifiers };
  if (!modifiers) info.text = last;
  return info;
}

async function key(cdp, how, name) {
  const info = keyInfo(name);
  const base = { key: info.key, code: info.code, windowsVirtualKeyCode: info.keyCode, nativeVirtualKeyCode: info.keyCode, modifiers: info.modifiers };
  if (how !== "su") await cdp.send("Input.dispatchKeyEvent", { ...base, type: info.text ? "keyDown" : "rawKeyDown", text: info.text });
  if (how !== "giù") await cdp.send("Input.dispatchKeyEvent", { ...base, type: "keyUp" });
}

async function evaluate(cdp, expression) {
  const out = await cdp.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (out.exceptionDetails) throw new Error(out.exceptionDetails.exception?.description ?? out.exceptionDetails.text);
  return out.result.value;
}

async function run(cdp, [command, ...args]) {
  switch (command) {
    case "foto": {
      let clip;
      if (args[1]) {
        const selector = JSON.stringify(args.slice(1).join(" "));
        const box = await evaluate(cdp, `(() => { const r = document.querySelector(${selector})?.getBoundingClientRect(); return r && { x: r.x, y: r.y, width: r.width, height: r.height }; })()`);
        if (!box) throw new Error(`nessun elemento per ${selector}`);
        clip = { ...box, scale: 1 };
      }
      const shot = await cdp.send("Page.captureScreenshot", { format: "png", clip });
      writeFileSync(args[0], Buffer.from(shot.data, "base64"));
      console.log(`schermata in ${args[0]}`);
      break;
    }
    case "js":
      console.log(JSON.stringify(await evaluate(cdp, args.join(" ")), null, 1));
      break;
    case "tasto":
      await key(cdp, args[0], args[1]);
      break;
    case "scrivi":
      await cdp.send("Input.insertText", { text: args.join(" ") });
      break;
    case "clic": {
      const selector = JSON.stringify(args.join(" "));
      const box = await evaluate(
        cdp,
        `(() => { const e = document.querySelector(${selector}); if (!e) return null; e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`,
      );
      if (!box) throw new Error(`nessun elemento per ${selector}`);
      const point = { x: box.x, y: box.y, button: "left", clickCount: 1 };
      await cdp.send("Input.dispatchMouseEvent", { ...point, type: "mouseMoved" });
      await cdp.send("Input.dispatchMouseEvent", { ...point, type: "mousePressed" });
      await cdp.send("Input.dispatchMouseEvent", { ...point, type: "mouseReleased" });
      break;
    }
    case "attesa":
      await new Promise((ok) => setTimeout(ok, Number(args[0])));
      break;
    case "misura": {
      const [width, height] = args.map(Number);
      if (!width) await cdp.send("Emulation.clearDeviceMetricsOverride");
      else await cdp.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
      break;
    }
    case "ricarica":
      await cdp.send("Page.reload");
      await new Promise((ok) => setTimeout(ok, 1500));
      break;
    default:
      throw new Error(`comando sconosciuto: ${command}`);
  }
}

const commands = [[]];
for (const arg of process.argv.slice(2)) {
  if (arg === "--") commands.push([]);
  else commands.at(-1).push(arg);
}

const cdp = await connect();
try {
  for (const command of commands) if (command.length) await run(cdp, command);
} finally {
  cdp.close();
}
