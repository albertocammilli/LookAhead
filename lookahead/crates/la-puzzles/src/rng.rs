//! Numeri casuali come li chiedono casi e scrambler.
//!
//! Il core non sceglie il generatore: riceve un [`Rng`] (l'app ne usa uno crittografico
//! seminato dal sistema, i test uno che ripete le estrazioni registrate dall'app Python).
//! Mescolare, scegliere ed estrarre seguono gli stessi passi di `random` di Python, così le
//! stesse estrazioni danno gli stessi stati.

/// Sorgente di numeri casuali.
pub trait Rng {
    /// Intero uniforme in `0..n` (`n` almeno 1).
    fn below(&mut self, n: usize) -> usize;
    /// Numero uniforme in `[0, 1)`.
    fn unit(&mut self) -> f64;
}

/// Mescola sul posto (Fisher-Yates dalla fine, come `random.shuffle`).
pub fn shuffle<T, R: Rng + ?Sized>(rng: &mut R, items: &mut [T]) {
    for i in (1..items.len()).rev() {
        let j = rng.below(i + 1);
        items.swap(i, j);
    }
}

/// Un elemento a caso (come `random.choice`).
pub fn choice<'a, T, R: Rng + ?Sized>(rng: &mut R, items: &'a [T]) -> &'a T {
    &items[rng.below(items.len())]
}

/// `k` elementi diversi in ordine casuale (come `random.sample` sulle liste corte).
pub fn sample<T: Clone, R: Rng + ?Sized>(rng: &mut R, items: &[T], k: usize) -> Vec<T> {
    let n = items.len();
    assert!(k <= n, "campione più grande della lista");
    let mut pool: Vec<T> = items.to_vec();
    let mut out = Vec::with_capacity(k);
    for i in 0..k {
        let j = rng.below(n - i);
        out.push(pool[j].clone());
        pool[j] = pool[n - i - 1].clone();
    }
    out
}

/// Indice estratto con i pesi dati (come `random.choices` con un solo elemento).
pub fn weighted_index<R: Rng + ?Sized>(rng: &mut R, weights: &[f64]) -> usize {
    assert!(!weights.is_empty(), "nessun peso");
    let mut cumulative = Vec::with_capacity(weights.len());
    let mut total = 0.0;
    for w in weights {
        total += w;
        cumulative.push(total);
    }
    let x = rng.unit() * total;
    // il primo indice con il cumulato oltre x, mai dopo l'ultimo
    let hi = weights.len() - 1;
    cumulative[..hi].partition_point(|&c| c <= x)
}

/// Generatore piccolo e ripetibile (SplitMix64) per test, esempi e misure: lo stesso seme dà
/// sempre la stessa sequenza. Non è adatto agli scramble veri, che usano il generatore del
/// sistema.
#[derive(Clone, Debug)]
pub struct SeededRng(u64);

impl SeededRng {
    pub fn new(seed: u64) -> SeededRng {
        SeededRng(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

impl Rng for SeededRng {
    fn below(&mut self, n: usize) -> usize {
        assert!(n > 0, "intervallo vuoto");
        let n = n as u64;
        // si scartano i valori dell'ultimo pezzo incompleto: nessun numero è favorito
        let limit = u64::MAX - u64::MAX % n;
        loop {
            let v = self.next_u64();
            if v < limit {
                return (v % n) as usize;
            }
        }
    }

    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Ripete estrazioni già fatte: serve ai test che confrontano il core con l'app Python. Ogni
/// richiesta deve arrivare nello stesso ordine e con lo stesso intervallo della registrazione,
/// altrimenti il codice non segue più gli stessi passi e il test si ferma.
pub struct ReplayRng {
    /// (ampiezza dell'intervallo, valore); ampiezza 0 = un numero in `[0, 1)`.
    draws: Vec<(usize, f64)>,
    at: usize,
}

impl ReplayRng {
    pub fn new(draws: Vec<(usize, f64)>) -> ReplayRng {
        ReplayRng { draws, at: 0 }
    }

    /// Tutte le estrazioni registrate sono state usate.
    pub fn finished(&self) -> bool {
        self.at == self.draws.len()
    }

    fn next(&mut self, n: usize) -> f64 {
        let (range, value) = *self.draws.get(self.at).unwrap_or_else(|| panic!("estrazione {} oltre la registrazione", self.at));
        assert_eq!(range, n, "estrazione {}: chiesto un numero sotto {n}, registrato sotto {range}", self.at);
        self.at += 1;
        value
    }
}

impl Rng for ReplayRng {
    fn below(&mut self, n: usize) -> usize {
        assert!(n > 0, "intervallo vuoto");
        self.next(n) as usize
    }

    fn unit(&mut self) -> f64 {
        self.next(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ripete i numeri dati.
    struct Fixed(Vec<usize>, usize);

    impl Rng for Fixed {
        fn below(&mut self, n: usize) -> usize {
            let v = self.0[self.1];
            self.1 += 1;
            assert!(v < n);
            v
        }
        fn unit(&mut self) -> f64 {
            let v = self.0[self.1];
            self.1 += 1;
            v as f64 / 100.0
        }
    }

    #[test]
    fn come_python() {
        // random.shuffle con _randbelow che dà 0, 2, 0: [2, 4, 3, 1]
        let mut x = [1, 2, 3, 4];
        shuffle(&mut Fixed(vec![0, 2, 0], 0), &mut x);
        assert_eq!(x, [2, 4, 3, 1]);
        assert_eq!(sample(&mut Fixed(vec![1, 1, 1], 0), &["a", "b", "c", "d"], 3), ["b", "d", "c"]);
        assert_eq!(*choice(&mut Fixed(vec![2], 0), &[5, 6, 7]), 7);
        assert_eq!(weighted_index(&mut Fixed(vec![0], 0), &[1.0, 1.0, 2.0]), 0);
        assert_eq!(weighted_index(&mut Fixed(vec![25], 0), &[1.0, 1.0, 2.0]), 1);
        assert_eq!(weighted_index(&mut Fixed(vec![50], 0), &[1.0, 1.0, 2.0]), 2);
        assert_eq!(weighted_index(&mut Fixed(vec![99], 0), &[1.0, 1.0, 2.0]), 2);
    }

    #[test]
    fn generatore_con_il_seme() {
        let mut a = SeededRng::new(7);
        let mut b = SeededRng::new(7);
        let mut counts = [0usize; 6];
        for _ in 0..6000 {
            let v = a.below(6);
            assert_eq!(v, b.below(6));
            counts[v] += 1;
            let u = a.unit();
            assert_eq!(u, b.unit());
            assert!((0.0..1.0).contains(&u));
        }
        assert!(counts.iter().all(|&c| (850..1150).contains(&c)), "{counts:?}");
        assert_ne!(SeededRng::new(8).below(1 << 40), SeededRng::new(9).below(1 << 40));
    }
}
