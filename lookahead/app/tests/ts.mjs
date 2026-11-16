// Fa caricare a Node (24 o più recente) i moduli TypeScript dell'interfaccia così come sono: Node
// toglie i tipi da solo, ma vuole l'estensione negli import relativi ("./pdf" → "./pdf.ts").
// Le prove importano questo file e poi i moduli con `await import(...)`.
import { registerHooks } from "node:module";

registerHooks({
  resolve(specifier, context, nextResolve) {
    try {
      return nextResolve(specifier, context);
    } catch (error) {
      if (specifier.startsWith(".") && !/\.[a-z]+$/.test(specifier)) return nextResolve(`${specifier}.ts`, context);
      throw error;
    }
  },
});

let failed = 0;
let passed = 0;

/** Una verifica: conta e, se fallisce, dice quale. */
export function check(ok, what) {
  if (ok) {
    passed += 1;
    return;
  }
  failed += 1;
  if (failed <= 20) console.error(`NON VA: ${what}`);
}

/** Riassunto finale; il processo esce con 1 se qualcosa non va. */
export function done(name) {
  console.log(`${name}: ${passed} verifiche a posto, ${failed} fallite`);
  if (failed) process.exit(1);
}
