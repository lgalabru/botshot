//! The house's learners (section 4): the inputs and target every recipe shares, ridge readouts
//! in float64, and the three recipes. A result is a pure function of the rows, the recipe and
//! its budget, so a checkpoint is the same file however the threads ran.

use botshot_kit::Rng;
use botshot_runner::Dense;

use super::ingredient::normal;
use super::market::{Account, OBS_LEN, Row, observe};

/// Inputs no recipe reads: the paper account's position and equity.
const ACCOUNT_INPUTS: [usize; 2] = [11, 12];
/// Steps the target sums.
pub const HORIZON: usize = 4;

/// Rows ready to learn from: inputs, target and weight per usable row.
pub struct Table {
    pub x: Vec<[f64; OBS_LEN]>,
    pub y: Vec<f64>,
    pub w: Vec<f64>,
    /// The episode of each row, for held-out splits.
    pub episode: Vec<u32>,
}

/// Builds the table: every row with `HORIZON` rows after it in its episode. The target is
/// `tanh(S₄ / (0.5 σ₄))`, `S₄` the next four `fair_ret` summed. `tail` weights the last `rows`
/// rows of the input by `weight`.
pub fn table(rows: &[Row], tail: Option<(usize, f64)>) -> Table {
    let n = rows.len();
    // Episode boundaries and lengths, for time_left.
    let mut starts = vec![0usize; n];
    let mut lengths = vec![0usize; n];
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j < n && rows[j].episode == rows[i].episode {
            j += 1;
        }
        for k in i..j {
            starts[k] = i;
            lengths[k] = j - i;
        }
        i = j;
    }
    let mut x = Vec::new();
    let mut sums = Vec::new();
    let mut w = Vec::new();
    let mut episode = Vec::new();
    let tail_from = tail.map(|(count, _)| n.saturating_sub(count));
    for t in 0..n {
        let end = starts[t] + lengths[t];
        if t + HORIZON >= end {
            continue;
        }
        let pos = t - starts[t];
        let account = Account {
            time_left: 1.0 - pos as f64 / lengths[t] as f64,
            position: 0.0,
            equity: 1.0,
        };
        let obs = episode_obs(rows, starts[t], t, account);
        x.push(obs);
        sums.push((1..=HORIZON).map(|h| rows[t + h].fair_ret).sum::<f64>());
        let weight = match (tail, tail_from) {
            (Some((_, weight)), Some(from)) if t >= from => weight,
            _ => 1.0,
        };
        w.push(weight);
        episode.push(rows[t].episode);
    }
    let count = sums.len().max(1) as f64;
    let mean = sums.iter().sum::<f64>() / count;
    let sd = (sums.iter().map(|s| (s - mean).powi(2)).sum::<f64>() / count)
        .sqrt()
        .max(1e-12);
    let y = sums.iter().map(|s| (s / (0.5 * sd)).tanh()).collect();
    Table { x, y, w, episode }
}

/// The observation within one episode: returns from before the episode do not leak in.
fn episode_obs(rows: &[Row], start: usize, t: usize, account: Account) -> [f64; OBS_LEN] {
    let obs = observe(&rows[start..=t], t - start, account);
    obs.map(f64::from)
}

/// Per-input mean and spread, with the account inputs switched off.
pub struct Scaler {
    pub mean: [f64; OBS_LEN],
    /// 1 / standard deviation; 0 for an input that is constant or not read.
    pub inv: [f64; OBS_LEN],
}

impl Scaler {
    pub fn fit(table: &Table) -> Self {
        let n = table.x.len().max(1) as f64;
        let mut mean = [0.0; OBS_LEN];
        let mut inv = [0.0; OBS_LEN];
        for i in 0..OBS_LEN {
            if ACCOUNT_INPUTS.contains(&i) {
                continue;
            }
            let m = table.x.iter().map(|x| x[i]).sum::<f64>() / n;
            let v = table.x.iter().map(|x| (x[i] - m).powi(2)).sum::<f64>() / n;
            mean[i] = m;
            inv[i] = if v > 1e-18 { 1.0 / v.sqrt() } else { 0.0 };
        }
        Self { mean, inv }
    }

    fn z(&self, x: &[f64; OBS_LEN]) -> [f64; OBS_LEN] {
        std::array::from_fn(|i| (x[i] - self.mean[i]) * self.inv[i])
    }
}

/// Solves `(A + λI) β = b` for a symmetric positive matrix by Cholesky; `None` when it fails.
fn solve(mut a: Vec<f64>, b: &[f64], d: usize, lambda: f64) -> Option<Vec<f64>> {
    for i in 0..d {
        a[i * d + i] += lambda;
    }
    // In place: the lower triangle becomes L.
    for j in 0..d {
        let mut diag = a[j * d + j];
        for k in 0..j {
            diag -= a[j * d + k] * a[j * d + k];
        }
        if diag <= 0.0 || !diag.is_finite() {
            return None;
        }
        let diag = diag.sqrt();
        a[j * d + j] = diag;
        for i in j + 1..d {
            let mut v = a[i * d + j];
            for k in 0..j {
                v -= a[i * d + k] * a[j * d + k];
            }
            a[i * d + j] = v / diag;
        }
    }
    let mut z = vec![0.0; d];
    for i in 0..d {
        let mut v = b[i];
        for k in 0..i {
            v -= a[i * d + k] * z[k];
        }
        z[i] = v / a[i * d + i];
    }
    let mut beta = vec![0.0; d];
    for i in (0..d).rev() {
        let mut v = z[i];
        for k in i + 1..d {
            v -= a[k * d + i] * beta[k];
        }
        beta[i] = v / a[i * d + i];
    }
    Some(beta)
}

/// A weighted ridge readout on features `h` (one row each), intercept unpenalised:
/// `(coefficients, intercept)`. λ = 10⁻³ × rows.
pub fn ridge(h: &[Vec<f64>], y: &[f64], w: &[f64]) -> (Vec<f64>, f64) {
    ridge_with(h, y, w, 1e-3)
}

/// [`ridge`] with λ = `per_row` × rows.
pub fn ridge_with(h: &[Vec<f64>], y: &[f64], w: &[f64], per_row: f64) -> (Vec<f64>, f64) {
    let d = h.first().map_or(0, Vec::len);
    let total: f64 = w.iter().sum::<f64>().max(1e-12);
    let mut hm = vec![0.0; d];
    let mut ym = 0.0;
    for ((row, yi), wi) in h.iter().zip(y).zip(w) {
        for (m, v) in hm.iter_mut().zip(row) {
            *m += wi * v;
        }
        ym += wi * yi;
    }
    for m in &mut hm {
        *m /= total;
    }
    ym /= total;
    let mut a = vec![0.0; d * d];
    let mut b = vec![0.0; d];
    let mut centred = vec![0.0; d];
    for ((row, yi), wi) in h.iter().zip(y).zip(w) {
        for k in 0..d {
            centred[k] = row[k] - hm[k];
        }
        let yc = yi - ym;
        for i in 0..d {
            let ci = wi * centred[i];
            b[i] += ci * yc;
            let line = &mut a[i * d..i * d + d];
            for j in 0..=i {
                line[j] += ci * centred[j];
            }
        }
    }
    for i in 0..d {
        for j in 0..i {
            a[j * d + i] = a[i * d + j];
        }
    }
    let lambda = per_row * h.len() as f64;
    let beta = solve(a, &b, d, lambda).unwrap_or_else(|| vec![0.0; d]);
    let intercept = ym - beta.iter().zip(&hm).map(|(b, m)| b * m).sum::<f64>();
    (beta, intercept)
}

/// A random tanh unit on the scaled inputs: `tanh(v · z + c)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    pub v: [f64; OBS_LEN],
    pub c: f64,
}

/// How far a unit's weights reach: the spread of `v · z` on scaled inputs.
const UNIT_GAIN: f64 = 1.5;

impl Unit {
    /// A unit that reads two inputs, so the readout can find what one input says while another
    /// is high: the feeds and the newest return are read more often than the older returns.
    pub fn draw(rng: &mut Rng) -> Self {
        let mut pool: Vec<usize> = (0..OBS_LEN)
            .filter(|i| !ACCOUNT_INPUTS.contains(i))
            .collect();
        // Feeds (13–22) and the newest return (1) twice over.
        pool.extend(13..23);
        pool.push(1);
        let mut v = [0.0; OBS_LEN];
        let gain = UNIT_GAIN;
        for _ in 0..2 {
            let i = *rng.pick(&pool).expect("inputs");
            v[i] += normal(rng) * gain;
        }
        Self { v, c: normal(rng) }
    }

    /// Four units over one random pair of inputs.
    pub fn quad(rng: &mut Rng) -> [Self; 4] {
        let mut pool: Vec<usize> = (13..23).collect();
        pool.push(1);
        let i = *rng.pick(&pool).expect("inputs");
        let j = loop {
            let j = *rng.pick(&pool).expect("inputs");
            if j != i {
                break j;
            }
        };
        let a = rng.range(0.6, 1.6);
        let c = rng.range(0.3, 1.2);
        std::array::from_fn(|k| {
            let (si, sj) = [(1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)][k];
            let mut v = [0.0; OBS_LEN];
            v[i] = si * a;
            v[j] = sj * a;
            Self { v, c }
        })
    }

    fn eval(&self, z: &[f64; OBS_LEN]) -> f64 {
        (self.v.iter().zip(z).map(|(a, b)| a * b).sum::<f64>() + self.c).tanh()
    }
}

/// A trained network, ready for `write_mlp`.
pub fn linear(table: &Table) -> Vec<Dense> {
    let scaler = Scaler::fit(table);
    let h: Vec<Vec<f64>> = table.x.iter().map(|x| scaler.z(x).to_vec()).collect();
    let (beta, intercept) = ridge(&h, &table.y, &table.w);
    let mut weights = vec![0.0f32; OBS_LEN];
    let mut bias = intercept;
    for i in 0..OBS_LEN {
        let w = beta[i] * scaler.inv[i];
        weights[i] = w as f32;
        bias -= w * scaler.mean[i];
    }
    vec![Dense {
        inputs: OBS_LEN,
        outputs: 1,
        weights,
        bias: vec![bias as f32],
        tanh: false,
    }]
}

/// One tanh layer of `units` and a ridge readout.
pub fn network(table: &Table, units: &[Unit]) -> Vec<Dense> {
    let scaler = Scaler::fit(table);
    let h: Vec<Vec<f64>> = table
        .x
        .iter()
        .map(|x| {
            let z = scaler.z(x);
            units.iter().map(|u| u.eval(&z)).collect()
        })
        .collect();
    let (beta, intercept) = ridge(&h, &table.y, &table.w);
    hidden(&scaler, units, &beta, intercept)
}

fn hidden(scaler: &Scaler, units: &[Unit], beta: &[f64], intercept: f64) -> Vec<Dense> {
    let width = units.len();
    let mut weights = vec![0.0f32; OBS_LEN * width];
    let mut bias = vec![0.0f32; width];
    for (j, unit) in units.iter().enumerate() {
        let mut b = unit.c;
        for i in 0..OBS_LEN {
            let w = unit.v[i] * scaler.inv[i];
            weights[i * width + j] = w as f32;
            b -= w * scaler.mean[i];
        }
        bias[j] = b as f32;
    }
    vec![
        Dense {
            inputs: OBS_LEN,
            outputs: width,
            weights,
            bias,
            tanh: true,
        },
        Dense {
            inputs: width,
            outputs: 1,
            weights: beta.iter().map(|b| *b as f32).collect(),
            bias: vec![intercept as f32],
            tanh: false,
        },
    ]
}

/// The straight units [`adapt`] corrects: the first ten of the linear block, one a feed.
pub const ADAPT_UNITS: usize = 10;
/// [`adapt`]'s ridge, λ = 120 however long the tape: a few hundred rows of tape are noisy, and
/// a light correction (λ = 10⁻³ × rows) fitted them so closely that a retrain lost money as
/// often as it won; a λ growing with the tape held a long show tape's correction down to a
/// seventh of what the twist took.
pub const ADAPT_LAMBDA: f64 = 120.0;

/// The forager's network refitted to a tape: its units and readout are kept, and a correction
/// on its straight feed units is fitted by ridge to what the network gets wrong on `tape`.
/// What the network knew of the other structures stays; what changed in a straight line on a
/// feed (the twist) is relearned from the recent rows.
pub fn adapt(data: &Table, tape: &Table, width: usize, seed: u64) -> Vec<Dense> {
    let mut rng = Rng::new(seed, "rff");
    let mut units = linear_units(width);
    while units.len() + 4 <= width {
        units.extend(Unit::quad(&mut rng));
    }
    while units.len() < width {
        units.push(Unit::draw(&mut rng));
    }
    let scaler = Scaler::fit(data);
    let features = |x: &[f64; OBS_LEN]| -> Vec<f64> {
        let z = scaler.z(x);
        units.iter().map(|u| u.eval(&z)).collect()
    };
    let h: Vec<Vec<f64>> = data.x.iter().map(features).collect();
    let (beta, intercept) = ridge(&h, &data.y, &data.w);
    let linear = ADAPT_UNITS.min(linear_units(width).len());
    let mut lin_h = Vec::with_capacity(tape.x.len());
    let mut residual = Vec::with_capacity(tape.x.len());
    for (x, y) in tape.x.iter().zip(&tape.y) {
        let f = features(x);
        let p = intercept + f.iter().zip(&beta).map(|(a, b)| a * b).sum::<f64>();
        residual.push(y - p);
        lin_h.push(f[..linear].to_vec());
    }
    let per_row = ADAPT_LAMBDA / tape.x.len().max(1) as f64;
    let (delta, shift) = ridge_with(&lin_h, &residual, &tape.w, per_row);
    let mut beta = beta;
    for (b, d) in beta.iter_mut().zip(&delta) {
        *b += d;
    }
    hidden(&scaler, &units, &beta, intercept + shift)
}

/// The forager's recipe: `width` tanh units and a ridge readout. The first units each read
/// one input gently, so the network holds a linear model; the rest come in fours over a random
/// pair of inputs, `tanh(c ± a zᵢ ± a zⱼ)`, from which the readout can build what one input says
/// while another is high or low.
pub fn rff(table: &Table, width: usize, seed: u64) -> Vec<Dense> {
    let mut rng = Rng::new(seed, "rff");
    let mut units = linear_units(width);
    while units.len() + 4 <= width {
        units.extend(Unit::quad(&mut rng));
    }
    while units.len() < width {
        units.push(Unit::draw(&mut rng));
    }
    network(table, &units)
}

/// The inputs in the order the linear block takes them: feeds, returns newest first, then the
/// book, the volatility and the clock.
const LINEAR_ORDER: [usize; 22] = [
    13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 23, 0,
];

/// Units that each pass one input through `tanh(0.25 z)`, nearly a straight line over the
/// inputs' usual range: up to `width` of them.
pub fn linear_units(width: usize) -> Vec<Unit> {
    LINEAR_ORDER
        .iter()
        .take(width)
        .map(|&i| {
            let mut v = [0.0; OBS_LEN];
            v[i] = 0.25;
            Unit { v, c: 0.0 }
        })
        .collect()
}

/// The taster's search: each round draws 8 units and keeps each that lowers the error on the
/// held-out episodes. Returns the units kept after each round, so checkpoint `k` is round `k`.
pub fn select(table: &Table, rounds: usize, seed: u64) -> Vec<Vec<Unit>> {
    let scaler = Scaler::fit(table);
    let z: Vec<[f64; OBS_LEN]> = table.x.iter().map(|x| scaler.z(x)).collect();
    let episodes: Vec<u32> = {
        let mut e = table.episode.clone();
        e.dedup();
        e
    };
    let held: Vec<bool> = if episodes.len() >= 2 {
        let cut = episodes.len() - episodes.len().div_ceil(4);
        let from = episodes[cut];
        table.episode.iter().map(|e| *e >= from).collect()
    } else {
        let cut = table.x.len() * 3 / 4;
        (0..table.x.len()).map(|i| i >= cut).collect()
    };
    let split = |col: &[f64], hold: bool| -> Vec<f64> {
        col.iter()
            .zip(&held)
            .filter(|(_, h)| **h == hold)
            .map(|(v, _)| *v)
            .collect()
    };
    let y_fit = split(&table.y, false);
    let y_hold = split(&table.y, true);
    let w_fit = split(&table.w, false);
    let mut gram = Gram::new(&y_fit, &w_fit);
    let mut hold_cols: Vec<Vec<f64>> = Vec::new();
    let mut best = gram.held_out_error(&hold_cols, &y_hold);
    let mut kept: Vec<Unit> = Vec::new();
    let mut out = Vec::new();
    let mut rng = Rng::new(seed, "select");
    for _ in 0..rounds {
        for _ in 0..8 {
            let unit = Unit::draw(&mut rng);
            let col: Vec<f64> = z.iter().map(|z| unit.eval(z)).collect();
            gram.push(split(&col, false));
            hold_cols.push(split(&col, true));
            let error = gram.held_out_error(&hold_cols, &y_hold);
            if error < best {
                best = error;
                kept.push(unit);
            } else {
                gram.pop();
                hold_cols.pop();
            }
        }
        out.push(kept.clone());
    }
    out
}

/// The weighted normal equations of a growing set of columns, with a constant column first,
/// so adding a column costs one pass over the rows.
struct Gram {
    y: Vec<f64>,
    w: Vec<f64>,
    cols: Vec<Vec<f64>>,
    /// Row-major, `(cols + 1)²`, the constant first.
    a: Vec<Vec<f64>>,
    b: Vec<f64>,
}

impl Gram {
    fn new(y: &[f64], w: &[f64]) -> Self {
        let total: f64 = w.iter().sum();
        let yb: f64 = w.iter().zip(y).map(|(w, y)| w * y).sum();
        Self {
            y: y.to_vec(),
            w: w.to_vec(),
            cols: Vec::new(),
            a: vec![vec![total]],
            b: vec![yb],
        }
    }

    fn push(&mut self, col: Vec<f64>) {
        let mut line = Vec::with_capacity(self.cols.len() + 2);
        line.push(self.w.iter().zip(&col).map(|(w, c)| w * c).sum());
        for other in &self.cols {
            line.push(
                self.w
                    .iter()
                    .zip(&col)
                    .zip(other)
                    .map(|((w, c), o)| w * c * o)
                    .sum(),
            );
        }
        line.push(self.w.iter().zip(&col).map(|(w, c)| w * c * c).sum());
        for (row, value) in self.a.iter_mut().zip(&line) {
            row.push(*value);
        }
        self.b.push(
            self.w
                .iter()
                .zip(&col)
                .zip(&self.y)
                .map(|((w, c), y)| w * c * y)
                .sum(),
        );
        self.a.push(line);
        self.cols.push(col);
    }

    fn pop(&mut self) {
        self.cols.pop();
        self.a.pop();
        for row in &mut self.a {
            row.pop();
        }
        self.b.pop();
    }

    /// The readout's coefficients, the constant first. The constant is not penalised.
    fn beta(&self) -> Vec<f64> {
        let d = self.a.len();
        let lambda = 1e-3 * self.y.len() as f64;
        let mut a: Vec<f64> = self.a.iter().flatten().copied().collect();
        for i in 1..d {
            a[i * d + i] += lambda;
        }
        solve(a, &self.b, d, 0.0).unwrap_or_else(|| {
            let mut beta = vec![0.0; d];
            beta[0] = self.b[0] / self.a[0][0].max(1e-12);
            beta
        })
    }

    fn held_out_error(&self, hold_cols: &[Vec<f64>], y_hold: &[f64]) -> f64 {
        let beta = self.beta();
        let n = y_hold.len().max(1) as f64;
        (0..y_hold.len())
            .map(|r| {
                let p = beta[0]
                    + hold_cols
                        .iter()
                        .zip(&beta[1..])
                        .map(|(c, b)| c[r] * b)
                        .sum::<f64>();
                (p - y_hold[r]).powi(2)
            })
            .sum::<f64>()
            / n
    }
}

/// The forager's network with the taster's kept units, for a checkpoint.
pub fn selected(table: &Table, units: &[Unit]) -> Vec<Dense> {
    if units.is_empty() {
        linear(table)
    } else {
        network(table, units)
    }
}

/// The target a network gives for one observation, in f64: for checks and the sweep.
pub fn predict(layers: &[Dense], obs: &[f32]) -> f64 {
    let mut values: Vec<f64> = obs.iter().map(|v| f64::from(*v)).collect();
    for layer in layers {
        let mut out = vec![0.0; layer.outputs];
        for (j, o) in out.iter_mut().enumerate() {
            let mut sum = f64::from(layer.bias[j]);
            for (i, v) in values.iter().enumerate() {
                sum += v * f64::from(layer.weights[i * layer.outputs + j]);
            }
            *o = if layer.tanh { sum.tanh() } else { sum };
        }
        values = out;
    }
    values[0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ridge_recovers_a_line() {
        let h: Vec<Vec<f64>> = (0..400)
            .map(|i| vec![i as f64 / 100.0, (i % 7) as f64])
            .collect();
        let y: Vec<f64> = h.iter().map(|r| 2.0 * r[0] - 0.5 * r[1] + 1.0).collect();
        let w = vec![1.0; 400];
        let (beta, intercept) = ridge(&h, &y, &w);
        assert!(
            (beta[0] - 2.0).abs() < 0.01 && (beta[1] + 0.5).abs() < 0.01,
            "{beta:?}"
        );
        assert!((intercept - 1.0).abs() < 0.05, "{intercept}");
    }
}
