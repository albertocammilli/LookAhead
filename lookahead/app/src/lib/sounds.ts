// Avvisi sonori dell'ispezione: un beep generato sul momento e la voce del sistema.

let audio: AudioContext | null = null;

/** Un beep breve (880 Hz, 0,14 s) con attacco e rilascio morbidi. */
export function beep() {
  try {
    audio ??= new AudioContext();
    const now = audio.currentTime;
    const tone = audio.createOscillator();
    const gain = audio.createGain();
    tone.frequency.value = 880;
    gain.gain.setValueAtTime(0, now);
    gain.gain.linearRampToValueAtTime(0.27, now + 0.007);
    gain.gain.setValueAtTime(0.27, now + 0.126);
    gain.gain.linearRampToValueAtTime(0, now + 0.14);
    tone.connect(gain).connect(audio.destination);
    tone.start(now);
    tone.stop(now + 0.15);
  } catch {
    // senza audio non c'è niente da fare: l'avviso a schermo resta
  }
}

/** Dice il testo con la voce del sistema; senza sintesi vocale, il beep. */
export function say(text: string, lang: string) {
  if (!("speechSynthesis" in window)) return beep();
  try {
    const speech = new SpeechSynthesisUtterance(text);
    speech.lang = lang === "it" ? "it-IT" : "en-US";
    speech.rate = 1.1;
    window.speechSynthesis.cancel();
    window.speechSynthesis.speak(speech);
  } catch {
    beep();
  }
}
