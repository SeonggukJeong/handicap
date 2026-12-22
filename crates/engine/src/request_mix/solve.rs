//! 횟수표와 목표에서, 차이의 제곱합이 가장 작은 0 이상의 흐름별 시작 횟수를 구한다.
//! 답이 여럿이면 제곱합이 가장 작은 것이다.
//!
//! 비교는 모두 엄격하고 같으면 앞의 것을 고른다. `+ − × ÷ √`만 쓴다 — 같은 입력이면
//! 어느 운영체제에서나 비트까지 같은 답이 나온다.

/// 직교화 뒤 남은 크기가 이 비율 이하면 앞의 것들로 만들 수 있는 것으로 본다.
const RANK_TOLERANCE: f64 = 1e-11;
const INDEPENDENT_TOLERANCE: f64 = 1e-10;
const ENTER_TOLERANCE: f64 = 1e-11;
const RESIDUAL_TOLERANCE: f64 = 1e-14;
const MULTIPLIER_TOLERANCE: f64 = 1e-13;
/// 제곱합을 줄인 답은 나가는 양이 (전체를 1로 볼 때) 이만큼 안에서 같아야 쓴다. 횟수의 크기가 많이
/// 다른 표에서는 독립 판정이 끝자리 오차에 걸려 `smallest`의 답이 어긋날 수 있다.
const SAME_LOAD_TOLERANCE: f64 = 1e-10;

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).fold(0.0, |sum, (x, y)| sum + x * y)
}

fn norm(v: &[f64]) -> f64 {
    dot(v, v).sqrt()
}

/// `y += factor × v`.
fn add_scaled(y: &mut [f64], factor: f64, v: &[f64]) {
    for (y, v) in y.iter_mut().zip(v) {
        *y += factor * v;
    }
}

fn divide(v: &mut [f64], by: f64) {
    for x in v {
        *x /= by;
    }
}

/// 직교 단위 벡터들의 방향을 뺀다. 끝자리까지 직교하도록 두 번 한다.
fn orthogonalize(v: &mut [f64], basis: &[Vec<f64>]) {
    for _ in 0..2 {
        for u in basis {
            let along = dot(u, v);
            add_scaled(v, -along, u);
        }
    }
}

/// 열마다 이어 붙인 표(줄 × 흐름).
pub(super) struct Table {
    rows: usize,
    columns: Vec<Vec<f64>>,
}

impl Table {
    /// `counts[줄][흐름]`.
    pub(super) fn new(counts: &[Vec<u32>], flows: usize) -> Self {
        Self {
            rows: counts.len(),
            columns: (0..flows)
                .map(|f| counts.iter().map(|row| f64::from(row[f])).collect())
                .collect(),
        }
    }

    pub(super) fn columns(&self) -> &[Vec<f64>] {
        &self.columns
    }

    /// 표 × 흐름별 시작 횟수 = 줄마다 나가는 횟수.
    pub(super) fn times(&self, x: &[f64]) -> Vec<f64> {
        let mut y = vec![0.0; self.rows];
        for (column, x) in self.columns.iter().zip(x) {
            add_scaled(&mut y, *x, column);
        }
        y
    }

    fn residual(&self, b: &[f64], x: &[f64]) -> Vec<f64> {
        let mut r = b.to_vec();
        for (column, x) in self.columns.iter().zip(x) {
            if *x != 0.0 {
                add_scaled(&mut r, -*x, column);
            }
        }
        r
    }
}

/// 횟수표마다 한 번 준비하고 시점마다 `solve`를 부른다.
pub(super) struct Solver {
    /// 표의 열 공간의 직교 기저.
    basis: Vec<Vec<f64>>,
    /// 기저 좌표로 줄인 표(계수 × 흐름).
    reduced: Table,
    /// 표의 null 공간 기저, 흐름마다 한 줄(흐름 × d).
    null_rows: Vec<Vec<f64>>,
    null_dim: usize,
    /// 열이 똑같은 흐름끼리.
    twins: Vec<Vec<usize>>,
}

impl Solver {
    pub(super) fn new(table: &Table) -> Self {
        let columns = table.columns();
        let flows = columns.len();
        let basis = column_basis(columns, table.rows);
        let reduced = Table {
            rows: basis.len(),
            columns: columns
                .iter()
                .map(|c| basis.iter().map(|q| dot(q, c)).collect())
                .collect(),
        };
        let null = null_basis(&reduced);
        let mut twins: Vec<Vec<usize>> = Vec::new();
        for (f, column) in columns.iter().enumerate() {
            match twins.iter_mut().find(|g| columns[g[0]] == *column) {
                Some(group) => group.push(f),
                None => twins.push(vec![f]),
            }
        }
        Self {
            basis,
            reduced,
            null_rows: (0..flows)
                .map(|f| null.iter().map(|v| v[f]).collect())
                .collect(),
            null_dim: null.len(),
            twins,
        }
    }

    /// `targets`(줄마다 0 이상)에 가장 가까운 흐름별 시작 횟수. 합을 1로 맞춰 풀고 끝에 곱한다.
    pub(super) fn solve(&self, targets: &[f64]) -> Vec<f64> {
        let total: f64 = targets.iter().sum();
        if total <= 0.0 {
            return vec![0.0; self.null_rows.len()];
        }
        let unit: Vec<f64> = targets.iter().map(|b| b / total).collect();
        let b: Vec<f64> = self.basis.iter().map(|q| dot(q, &unit)).collect();
        let mut x = nearest(&self.reduced, &b);
        if self.null_dim > 0 {
            let mut y = x.clone();
            self.smallest(&mut y);
            let sent = self.reduced.times(&x);
            if norm(&self.reduced.residual(&sent, &y)) <= SAME_LOAD_TOLERANCE {
                x = y;
            }
        }
        for group in &self.twins {
            let mean = group.iter().map(|&f| x[f]).sum::<f64>() / group.len() as f64;
            for &f in group {
                x[f] = mean;
            }
        }
        for v in &mut x {
            *v *= total;
        }
        x
    }

    /// 나가는 요청이 `x`와 같은 0 이상의 답 가운데 제곱합이 가장 작은 것으로 바꾼다.
    ///
    /// `x = p + N t`(p ⟂ N)이므로 `|t|²`를 `x ≥ 0` 아래 줄이면 된다. `x_i = 0`으로 묶은
    /// 흐름의 집합(`working`)을 한 걸음에 하나씩 바꾸는 primal active-set이다.
    fn smallest(&self, x: &mut [f64]) {
        let rows = &self.null_rows;
        let flows = x.len();
        let mut t = vec![0.0; self.null_dim];
        for (row, x) in rows.iter().zip(x.iter()) {
            add_scaled(&mut t, *x, row);
        }
        let p: Vec<f64> = rows
            .iter()
            .zip(x.iter())
            .map(|(r, x)| x - dot(r, &t))
            .collect();
        let mut working: Vec<usize> = Vec::new();
        let mut basis = self.basis_of(&working);
        for (f, x) in x.iter().enumerate() {
            if *x == 0.0 {
                if let Some(v) = self.extend(basis.as_deref(), f) {
                    working.push(f);
                    if let Some(basis) = basis.as_mut() {
                        basis.push(v);
                    }
                }
            }
        }
        for _ in 0..20 * flows + 20 {
            let (goal, multipliers) = self.smallest_on(&working, &p);
            let step: Vec<f64> = goal.iter().zip(&t).map(|(g, t)| g - t).collect();
            // 가는 길에 가장 먼저 0에 닿는 흐름.
            let mut ratio = 1.0;
            let mut blocking = None;
            for f in 0..flows {
                if working.contains(&f) {
                    continue;
                }
                let slope = dot(&rows[f], &step);
                let at_goal = p[f] + dot(&rows[f], &goal);
                if slope < 0.0 && at_goal < 0.0 {
                    let r = (x[f] / -slope).min(1.0);
                    if r < ratio || (blocking.is_none() && r <= ratio) {
                        if let Some(v) = self.extend(basis.as_deref(), f) {
                            ratio = r;
                            blocking = Some((f, v));
                        }
                    }
                }
            }
            let blocked = blocking.is_some();
            match blocking {
                Some((f, v)) => {
                    add_scaled(&mut t, ratio, &step);
                    working.push(f);
                    if let Some(basis) = basis.as_mut() {
                        basis.push(v);
                    }
                }
                None => t = goal,
            }
            for (f, x) in x.iter_mut().enumerate() {
                *x = if working.contains(&f) {
                    0.0
                } else {
                    (p[f] + dot(&rows[f], &t)).max(0.0)
                };
            }
            if blocked {
                continue;
            }
            // 묶음을 풀면 제곱합이 줄어드는 흐름.
            let mut least = -MULTIPLIER_TOLERANCE * norm(&t);
            let mut release = None;
            for (at, (&f, multiplier)) in working.iter().zip(&multipliers).enumerate() {
                let size = multiplier * norm(&rows[f]);
                if size < least {
                    least = size;
                    release = Some(at);
                }
            }
            let Some(at) = release else { return };
            working.remove(at);
            basis = self.basis_of(&working);
        }
    }

    /// 흐름 `f`의 null 줄을 `basis`에 직교화한 단위 벡터. 독립이 아니거나 `basis`가 없으면 `None`.
    fn extend(&self, basis: Option<&[Vec<f64>]>, f: usize) -> Option<Vec<f64>> {
        let basis = basis?;
        let mut v = self.null_rows[f].clone();
        let before = norm(&v);
        if before <= RANK_TOLERANCE {
            return None;
        }
        orthogonalize(&mut v, basis);
        let left = norm(&v);
        if left <= INDEPENDENT_TOLERANCE * before {
            return None;
        }
        divide(&mut v, left);
        Some(v)
    }

    /// `working`의 null 줄을 든 순서대로 직교화한 기저. 앞의 것들과 독립이 아닌 줄이 있으면
    /// `None` — 그 줄이 빠지기 전에는 어느 흐름도 더 묶지 않는다.
    fn basis_of(&self, working: &[usize]) -> Option<Vec<Vec<f64>>> {
        let mut basis = Vec::with_capacity(working.len());
        for &f in working {
            let v = self.extend(Some(&basis), f)?;
            basis.push(v);
        }
        Some(basis)
    }

    /// `working`의 흐름을 0으로 묶었을 때(`N_W t = −p_W`) `|t|`가 가장 작은 `t`와,
    /// `t = N_Wᵀ λ`인 승수 `λ`.
    fn smallest_on(&self, working: &[usize], p: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let size = working.len();
        let mut q: Vec<Vec<f64>> = Vec::with_capacity(size);
        // N_Wᵀ = Q R. `r[줄][열]`.
        let mut r = vec![vec![0.0; size]; size];
        let mut along: Vec<f64> = Vec::with_capacity(size);
        for (a, &f) in working.iter().enumerate() {
            let mut v = self.null_rows[f].clone();
            let mut rest = -p[f];
            for _ in 0..2 {
                for (b, u) in q.iter().enumerate() {
                    let h = dot(u, &v);
                    r[b][a] += h;
                    add_scaled(&mut v, -h, u);
                    rest -= h * along[b];
                }
            }
            let left = norm(&v);
            r[a][a] = left;
            divide(&mut v, left);
            q.push(v);
            along.push(rest / left);
        }
        let mut t = vec![0.0; self.null_dim];
        for (u, c) in q.iter().zip(&along) {
            add_scaled(&mut t, *c, u);
        }
        (t, back_substitute(&r, along))
    }
}

/// 위삼각 `r`로 `r z = y`를 푼다.
fn back_substitute(r: &[Vec<f64>], mut y: Vec<f64>) -> Vec<f64> {
    for k in (0..y.len()).rev() {
        let known = r[k][k + 1..].iter().zip(&y[k + 1..]);
        let rest = known.fold(y[k], |rest, (r, z)| rest - r * z);
        y[k] = rest / r[k][k];
    }
    y
}

/// 열 공간의 직교 기저 — 남은 크기가 가장 큰 열부터 고르는 수정 그람–슈미트.
fn column_basis(columns: &[Vec<f64>], rows: usize) -> Vec<Vec<f64>> {
    let largest = columns.iter().map(|c| norm(c)).fold(0.0, f64::max);
    let mut left = columns.to_vec();
    let mut basis: Vec<Vec<f64>> = Vec::new();
    while basis.len() < columns.len().min(rows) {
        let mut pick = 0;
        let mut size = 0.0;
        for (j, v) in left.iter().enumerate() {
            let n = norm(v);
            if n > size {
                size = n;
                pick = j;
            }
        }
        if size <= RANK_TOLERANCE * largest {
            break;
        }
        let mut v = left[pick].clone();
        orthogonalize(&mut v, &basis);
        let n = norm(&v);
        divide(&mut v, n);
        for w in &mut left {
            let along = dot(&v, w);
            add_scaled(w, -along, &v);
        }
        basis.push(v);
    }
    basis
}

/// 줄이 서로 독립인 표의 null 공간 직교 기저. 줄 공간에 단위 벡터를 하나씩 채워 얻는다.
fn null_basis(reduced: &Table) -> Vec<Vec<f64>> {
    let flows = reduced.columns.len();
    let mut basis: Vec<Vec<f64>> = Vec::with_capacity(flows);
    let push = |mut v: Vec<f64>, basis: &mut Vec<Vec<f64>>| {
        orthogonalize(&mut v, basis);
        let n = norm(&v);
        divide(&mut v, n);
        basis.push(v);
    };
    for i in 0..reduced.rows {
        push(reduced.columns.iter().map(|c| c[i]).collect(), &mut basis);
    }
    while basis.len() < flows {
        // 지금 기저에서 가장 먼 단위 벡터. 끝자리 차이로 뒤의 것을 고르지 않게 폭을 둔다.
        let mut pick = 0;
        let mut distance = -1.0;
        for e in 0..flows {
            let d = basis.iter().fold(1.0, |d, u| d - u[e] * u[e]);
            if d > distance + 1e-9 {
                distance = d;
                pick = e;
            }
        }
        let mut unit = vec![0.0; flows];
        unit[pick] = 1.0;
        push(unit, &mut basis);
    }
    basis.split_off(reduced.rows)
}

/// `|b − 표 × x|`가 가장 작은 `x ≥ 0`(Lawson–Hanson NNLS).
fn nearest(table: &Table, b: &[f64]) -> Vec<f64> {
    let columns = &table.columns;
    let flows = columns.len();
    let sizes: Vec<f64> = columns.iter().map(|c| norm(c)).collect();
    let small = RESIDUAL_TOLERANCE * norm(b);
    let mut x = vec![0.0; flows];
    let mut active = vec![false; flows];
    // 넣어도 나아지지 않은 열. 다른 열로 나아지면 다시 넣어 볼 수 있다.
    let mut barred = vec![false; flows];
    for _ in 0..10 * flows + 10 {
        let residual = table.residual(b, &x);
        let error = norm(&residual);
        if error <= small {
            break;
        }
        let mut entering = None;
        let mut best = ENTER_TOLERANCE * error;
        for (j, column) in columns.iter().enumerate() {
            if active[j] || barred[j] || sizes[j] <= 0.0 {
                continue;
            }
            let pull = dot(column, &residual) / sizes[j];
            if pull > best {
                best = pull;
                entering = Some(j);
            }
        }
        let Some(j) = entering else { break };
        match admit(table, b, &x, &active, j) {
            Some((new_x, new_active)) if norm(&table.residual(b, &new_x)) < error => {
                x = new_x;
                active = new_active;
                barred.fill(false);
            }
            _ => barred[j] = true,
        }
    }
    x
}

/// 열 `j`를 활성에 넣고 활성 열의 최소 제곱해가 모두 양수가 될 때까지 나머지를 뺀다.
/// 활성 열이 독립이 아니거나 새 열의 해가 양수가 아니면 `None`.
fn admit(
    table: &Table,
    b: &[f64],
    x: &[f64],
    active: &[bool],
    j: usize,
) -> Option<(Vec<f64>, Vec<bool>)> {
    let mut x = x.to_vec();
    let mut active = active.to_vec();
    active[j] = true;
    let mut first = true;
    loop {
        let picked: Vec<usize> = (0..x.len()).filter(|&f| active[f]).collect();
        let z = least_squares(table, &picked, b)?;
        if first {
            let at = picked.iter().position(|&f| f == j)?;
            if z[at] <= 0.0 {
                return None;
            }
            first = false;
        }
        // 지금 `x`에서 `z`로 가는 길에 가장 먼저 0에 닿는 열.
        let mut ratio = 1.0;
        let mut leaving = None;
        for (&f, z) in picked.iter().zip(&z) {
            if *z <= 0.0 {
                let r = x[f] / (x[f] - z);
                if r < ratio || leaving.is_none() {
                    ratio = r;
                    leaving = Some(f);
                }
            }
        }
        let Some(leaving) = leaving else {
            x.fill(0.0);
            for (&f, z) in picked.iter().zip(&z) {
                x[f] = *z;
            }
            return Some((x, active));
        };
        for (&f, z) in picked.iter().zip(&z) {
            x[f] += ratio * (z - x[f]);
            if f == leaving || x[f] <= 0.0 {
                x[f] = 0.0;
                active[f] = false;
            }
        }
    }
}

/// 고른 열만으로 푼 최소 제곱해(Householder). 열이 독립이 아니면 `None`.
fn least_squares(table: &Table, picked: &[usize], b: &[f64]) -> Option<Vec<f64>> {
    let size = picked.len();
    if size > table.rows {
        return None;
    }
    let mut a: Vec<Vec<f64>> = picked.iter().map(|&f| table.columns[f].clone()).collect();
    let mut y = b.to_vec();
    let mut r = vec![vec![0.0; size]; size];
    for k in 0..size {
        let whole = norm(&table.columns[picked[k]]);
        let left = norm(&a[k][k..]);
        if left <= RANK_TOLERANCE * whole {
            return None;
        }
        let (done, rest) = a.split_at_mut(k + 1);
        let v = &mut done[k][k..];
        let diagonal = if v[0] > 0.0 { -left } else { left };
        v[0] -= diagonal;
        let vv = dot(v, v);
        for (j, column) in rest.iter_mut().enumerate() {
            let f = 2.0 * dot(v, &column[k..]) / vv;
            add_scaled(&mut column[k..], -f, v);
            r[k][k + 1 + j] = column[k];
        }
        let f = 2.0 * dot(v, &y[k..]) / vv;
        add_scaled(&mut y[k..], -f, v);
        r[k][k] = diagonal;
    }
    y.truncate(size);
    Some(back_substitute(&r, y))
}
