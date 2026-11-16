//! Scorta di scramble: un thread ne tiene pronti alcuni per il canale in uso (l'evento, o il
//! caso dell'allenamento), così dopo una solve il prossimo c'è già.
//!
//! La scorta degli eventi si salva con i dati (vedi `Core::save_scrambles`): all'avvio il primo
//! scramble c'è già e le tabelle dei risolutori (mezzo secondo per il 3x3) si costruiscono qui,
//! senza far aspettare la finestra.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use la_scramble::SystemRng;

/// Quanti scramble tenere pronti per il canale in uso.
const TARGET: usize = 10;
/// Quanti per i casi dell'allenamento (cambiano a ogni solve: ne bastano pochi).
const TARGET_CASE: usize = 2;

/// Chi aspetta uno scramble che la scorta non aveva: riceve il canale appena ce n'è uno.
pub type Listener = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Default)]
struct Stock {
    queues: HashMap<String, VecDeque<String>>,
    /// I canali da tenere riforniti, dal più urgente.
    wanted: Vec<String>,
    /// In pausa: all'avvio la scorta si riempie solo dopo il primo disegno della finestra.
    held: bool,
    /// Il canale di cui si aspetta uno scramble, e a chi dirlo.
    waiting: Option<String>,
    /// Canali da scaldare quando non c'è altro da fare: uno scramble ciascuno costruisce le
    /// tabelle del loro risolutore (fino a mezzo secondo la prima volta), così cambiare evento
    /// non fa aspettare.
    warm: VecDeque<String>,
    listener: Option<Listener>,
    stop: bool,
}

fn target(channel: &str) -> usize {
    if is_case(channel) { TARGET_CASE } else { TARGET }
}

fn is_case(channel: &str) -> bool {
    channel.starts_with("case:")
}

/// Il prossimo canale da scaldare che non ha ancora uno scramble pronto.
fn next_warm(stock: &mut Stock) -> Option<String> {
    while let Some(channel) = stock.warm.pop_front() {
        if stock.queues.get(&channel).is_none_or(VecDeque::is_empty) {
            return Some(channel);
        }
    }
    None
}

#[derive(Clone)]
pub struct Scrambles {
    shared: Arc<(Mutex<Stock>, Condvar)>,
}

impl Scrambles {
    /// Avvia il thread che rifornisce la scorta.
    pub fn start() -> Scrambles {
        let shared = Arc::new((Mutex::new(Stock::default()), Condvar::new()));
        let worker = Arc::clone(&shared);
        thread::Builder::new()
            .name("scramble".to_owned())
            .spawn(move || {
                let mut rng = SystemRng::new();
                let (lock, signal) = &*worker;
                loop {
                    let channel = {
                        let mut stock = lock.lock().expect("scorta degli scramble");
                        loop {
                            if stock.stop {
                                return;
                            }
                            // in pausa si genera solo per chi sta aspettando
                            let next = match (&stock.waiting, stock.held) {
                                (Some(channel), true) => Some(channel.clone()),
                                (_, true) => None,
                                _ => {
                                    let wanted = stock.wanted.iter().find(|c| stock.queues.get(*c).map_or(0, VecDeque::len) < target(c)).cloned();
                                    wanted.or_else(|| next_warm(&mut stock))
                                }
                            };
                            match next {
                                Some(channel) => break channel,
                                None => stock = signal.wait(stock).expect("scorta degli scramble"),
                            }
                        }
                    };
                    // la generazione avviene fuori dal blocco: chi chiede uno scramble non aspetta
                    let scramble = la_scramble::generate(&channel, &mut rng);
                    let tell = {
                        let mut stock = lock.lock().expect("scorta degli scramble");
                        let made = scramble.is_ok();
                        match scramble {
                            Ok(scramble) => stock.queues.entry(channel.clone()).or_default().push_back(scramble),
                            // canale che non si può generare: non lo si chiede più
                            Err(_) => stock.wanted.retain(|c| *c != channel),
                        }
                        if stock.waiting.as_ref() == Some(&channel) {
                            stock.waiting = None;
                            stock.listener.clone().filter(|_| made)
                        } else {
                            None
                        }
                    };
                    // fuori dal blocco: chi ascolta riprende lo scramble con `try_take`
                    if let Some(listener) = tell {
                        listener(&channel);
                    }
                }
            })
            .expect("thread degli scramble");
        Scrambles { shared }
    }

    /// Da adesso la scorta si tiene per questi canali (il primo è quello in uso).
    pub fn want(&self, channels: &[String]) {
        let (lock, signal) = &*self.shared;
        let mut stock = lock.lock().expect("scorta degli scramble");
        stock.wanted = channels.to_vec();
        // i casi non più richiesti non servono: la scorta degli eventi invece resta
        stock.queues.retain(|c, _| !is_case(c) || channels.contains(c));
        signal.notify_all();
    }

    /// Mette in pausa (o fa ripartire) il rifornimento: chi aspetta uno scramble è servito lo stesso.
    pub fn hold(&self, held: bool) {
        let (lock, signal) = &*self.shared;
        lock.lock().expect("scorta degli scramble").held = held;
        signal.notify_all();
    }

    /// Quando non c'è altro da fare prepara uno scramble per ciascuno di questi canali.
    pub fn warm(&self, channels: &[String]) {
        let (lock, signal) = &*self.shared;
        lock.lock().expect("scorta degli scramble").warm = channels.iter().cloned().collect();
        signal.notify_all();
    }

    /// Chi avvisare quando arriva uno scramble aspettato (vedi `take_or_notify`).
    pub fn set_listener(&self, listener: Listener) {
        let (lock, _) = &*self.shared;
        lock.lock().expect("scorta degli scramble").listener = Some(listener);
    }

    /// Uno scramble del canale solo se è già pronto: non genera mai. Se non c'è, il listener
    /// sarà avvisato (dal thread della scorta, mai da chi chiama) appena ne arriva uno.
    pub fn take_or_notify(&self, channel: &str) -> Option<String> {
        let (lock, signal) = &*self.shared;
        let mut stock = lock.lock().expect("scorta degli scramble");
        let ready = stock.queues.get_mut(channel).and_then(VecDeque::pop_front);
        if ready.is_none() {
            stock.waiting = Some(channel.to_owned());
        }
        signal.notify_all();
        ready
    }

    /// Uno scramble del canale solo se è già pronto: non genera mai.
    pub fn try_take(&self, channel: &str) -> Option<String> {
        let (lock, signal) = &*self.shared;
        let mut stock = lock.lock().expect("scorta degli scramble");
        let ready = stock.queues.get_mut(channel).and_then(VecDeque::pop_front);
        signal.notify_all();
        ready
    }

    /// La scorta degli eventi, da salvare (i casi dell'allenamento cambiano a ogni solve: no).
    pub fn snapshot(&self) -> BTreeMap<String, Vec<String>> {
        let (lock, _) = &*self.shared;
        let stock = lock.lock().expect("scorta degli scramble");
        stock.queues.iter().filter(|(c, q)| !is_case(c) && !q.is_empty()).map(|(c, q)| (c.clone(), q.iter().cloned().collect())).collect()
    }

    /// Rimette la scorta salvata, davanti a quella generata da adesso.
    pub fn restore(&self, saved: &BTreeMap<String, Vec<String>>) {
        let (lock, signal) = &*self.shared;
        let mut stock = lock.lock().expect("scorta degli scramble");
        for (channel, texts) in saved.iter().filter(|(c, _)| !is_case(c)) {
            let queue = stock.queues.entry(channel.clone()).or_default();
            for text in texts.iter().rev().filter(|t| !t.is_empty()) {
                queue.push_front(text.clone());
            }
            queue.truncate(TARGET);
        }
        signal.notify_all();
    }

    /// Uno scramble del canale: dalla scorta se c'è, altrimenti generato subito.
    pub fn take(&self, channel: &str) -> Result<String, la_scramble::ScrambleError> {
        let (lock, signal) = &*self.shared;
        let ready = {
            let mut stock = lock.lock().expect("scorta degli scramble");
            let ready = stock.queues.get_mut(channel).and_then(VecDeque::pop_front);
            signal.notify_all();
            ready
        };
        match ready {
            Some(scramble) => Ok(scramble),
            None => la_scramble::generate(channel, &mut SystemRng::new()),
        }
    }

    /// Rimette in testa uno scramble non usato (per esempio tornando a quello di prima).
    pub fn put_back(&self, channel: &str, scramble: String) {
        let (lock, _) = &*self.shared;
        lock.lock().expect("scorta degli scramble").queues.entry(channel.to_owned()).or_default().push_front(scramble);
    }

    /// Quanti scramble pronti ha un canale.
    pub fn ready(&self, channel: &str) -> usize {
        let (lock, _) = &*self.shared;
        lock.lock().expect("scorta degli scramble").queues.get(channel).map_or(0, VecDeque::len)
    }

    pub fn stop(&self) {
        let (lock, signal) = &*self.shared;
        lock.lock().expect("scorta degli scramble").stop = true;
        signal.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn la_scorta_si_riempie_e_si_svuota() {
        let scrambles = Scrambles::start();
        assert_eq!(scrambles.ready("222"), 0);
        // senza scorta lo scramble arriva lo stesso
        assert_eq!(scrambles.take("222").unwrap().split(' ').count(), 11);
        scrambles.want(&["222".to_owned(), "case:pll_Ua@v2-yellow-green".to_owned()]);
        let start = Instant::now();
        while (scrambles.ready("222") < TARGET || scrambles.ready("case:pll_Ua@v2-yellow-green") < TARGET_CASE) && start.elapsed() < Duration::from_secs(60) {
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!((scrambles.ready("222"), scrambles.ready("case:pll_Ua@v2-yellow-green")), (TARGET, TARGET_CASE));
        let first = scrambles.take("222").unwrap();
        scrambles.put_back("222", first.clone());
        assert_eq!(scrambles.take("222").unwrap(), first);
        // cambiando canale i casi vecchi si buttano, gli eventi restano
        scrambles.want(&["clock".to_owned()]);
        assert_eq!(scrambles.ready("case:pll_Ua@v2-yellow-green"), 0);
        assert!(scrambles.ready("222") >= TARGET - 1);
        assert!(scrambles.take("boh").is_err());
        scrambles.want(&["boh".to_owned()]);
        scrambles.stop();
    }

    /// Aspetta finché `ok` è vero, al massimo un minuto.
    fn until(ok: impl Fn() -> bool) {
        let start = Instant::now();
        while !ok() && start.elapsed() < Duration::from_secs(60) {
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn in_pausa_si_serve_solo_chi_aspetta_poi_si_scalda() {
        let scrambles = Scrambles::start();
        let heard = Arc::new(Mutex::new(Vec::<String>::new()));
        let log = Arc::clone(&heard);
        scrambles.set_listener(Arc::new(move |channel: &str| log.lock().unwrap().push(channel.to_owned())));
        // la scorta salvata torna davanti, e si salvano solo gli eventi
        let saved = BTreeMap::from([("pyram".to_owned(), vec!["L R".to_owned(), "U B".to_owned()]), ("case:x".to_owned(), vec!["R".to_owned()])]);
        scrambles.restore(&saved);
        assert_eq!(scrambles.snapshot(), BTreeMap::from([("pyram".to_owned(), vec!["L R".to_owned(), "U B".to_owned()])]));
        scrambles.hold(true);
        scrambles.want(&["pyram".to_owned()]);
        assert_eq!(scrambles.take_or_notify("pyram").as_deref(), Some("L R"));
        // in pausa la scorta non si riempie...
        thread::sleep(Duration::from_millis(200));
        assert_eq!(scrambles.ready("pyram"), 1);
        // ...ma chi aspetta un canale vuoto è servito, e avvisato dal thread della scorta
        assert_eq!(scrambles.take_or_notify("222"), None);
        until(|| !heard.lock().unwrap().is_empty());
        assert_eq!(*heard.lock().unwrap(), ["222"]);
        assert_eq!(scrambles.try_take("222").unwrap().split(' ').count(), 11);
        assert_eq!(scrambles.ready("222"), 0);
        // fuori pausa: prima la scorta del canale in uso, poi uno scramble per canale da scaldare
        scrambles.warm(&["skewb".to_owned(), "pyram".to_owned()]);
        scrambles.hold(false);
        until(|| scrambles.ready("pyram") >= TARGET && scrambles.ready("skewb") == 1);
        thread::sleep(Duration::from_millis(100));
        assert_eq!((scrambles.ready("pyram"), scrambles.ready("skewb")), (TARGET, 1));
        assert_eq!(heard.lock().unwrap().len(), 1);
        scrambles.stop();
    }
}
