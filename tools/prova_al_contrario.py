"""Prova al contrario: introduce un errore alla volta nel codice Rust e controlla che i test falliscano.

    .venv\\Scripts\\python.exe tools\\prova_al_contrario.py <blocco> [numero ...]

`<blocco>` è un file di `tools/mutazioni/` senza estensione (stackmat, casi, scramble, timer).
Il file dice quali test lanciare (`test`: argomenti di `cargo test`) e l'elenco degli errori
(`mutations`: file rispetto a `lookahead/`, testo da cercare, testo da mettere al suo posto).
Il testo da cercare deve comparire una volta sola. Dopo ogni prova il file torna com'era.

Un errore "PASSATO" non viene scoperto dai test: ai dati d'oro manca uno scenario (lo si
aggiunge all'esportatore in `tools/dati_oro/`), oppure l'errore non cambia il comportamento
(e allora si toglie dall'elenco, scrivendo perché).
"""
import json
import pathlib
import subprocess
import sys

PROJECT = pathlib.Path(__file__).resolve().parent.parent
CWD = PROJECT / "lookahead"
# oltre questo tempo i test si considerano bloccati dall'errore introdotto
TIMEOUT_S = 900


def main():
    name = sys.argv[1]
    spec = json.loads((PROJECT / "tools" / "mutazioni" / f"{name}.json").read_text(encoding="utf-8"))
    only = {int(x) for x in sys.argv[2:]}
    survived = []
    for i, (file, old, new) in enumerate(spec["mutations"]):
        if only and i not in only:
            continue
        path = CWD / file
        original = path.read_text(encoding="utf-8")
        if original.count(old) != 1:
            print(f"{i}: il testo compare {original.count(old)} volte in {file}: non applicata  {old[:70]!r}", flush=True)
            survived.append(i)
            continue
        path.write_text(original.replace(old, new), encoding="utf-8", newline="\n")
        try:
            r = subprocess.run(["cargo", "test", *spec["test"]], cwd=CWD, capture_output=True, text=True, encoding="utf-8",
                               errors="replace", timeout=TIMEOUT_S)
            compile_error = "error[" in r.stderr or "could not compile" in r.stderr
            verdict = "non compila" if compile_error else "scoperto" if r.returncode != 0 else "PASSATO"
        except subprocess.TimeoutExpired:
            # un errore che fa girare a vuoto i test (un ciclo che non finisce) è comunque scoperto;
            # il programma dei test rimasto acceso va chiuso a mano (Gestione attività)
            verdict = "scoperto (i test non finiscono)"
        finally:
            path.write_text(original, encoding="utf-8", newline="\n")
        print(f"{i}: {verdict}  {old[:60]!r} -> {new[:60]!r}", flush=True)
        if not verdict.startswith("scoperto"):
            survived.append(i)
    print("da guardare:", survived or "nessuno", flush=True)


if __name__ == "__main__":
    main()
