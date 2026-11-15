//! Scorta di scramble: un thread ne tiene pronti alcuni per il canale in uso (l'evento, o il
//! caso dell'allenamento), così dopo una solve il prossimo c'è già.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use la_scramble::SystemRng;

/// Quanti scramble tenere pronti per il canale in uso.
const TARGET: usize = 10;
/// Quanti per i casi dell'allenamento (cambiano a ogni solve: ne bastano pochi).
const TARGET_CASE: usize = 2;

#[derive(Default)]
struct Stock {
    queues: HashMap<String, VecDeque<String>>,
    /// I canali da tenere riforniti, dal più urgente.
    wanted: Vec<String>,
    stop: bool,
}

fn target(channel: &str) -> usize {
    if channel.starts_with("case:") { TARGET_CASE } else { TARGET }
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
                            let next = stock.wanted.iter().find(|c| stock.queues.get(*c).map_or(0, VecDeque::len) < target(c)).cloned();
                            match next {
                                Some(channel) => break channel,
                                None => stock = signal.wait(stock).expect("scorta degli scramble"),
                            }
                        }
                    };
                    // la generazione avviene fuori dal blocco: chi chiede uno scramble non aspetta
                    let scramble = la_scramble::generate(&channel, &mut rng);
                    let mut stock = lock.lock().expect("scorta degli scramble");
                    match scramble {
                        Ok(scramble) => stock.queues.entry(channel).or_default().push_back(scramble),
                        // canale che non si può generare: non lo si chiede più
                        Err(_) => stock.wanted.retain(|c| *c != channel),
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
        stock.queues.retain(|c, _| !c.starts_with("case:") || channels.contains(c));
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
}
