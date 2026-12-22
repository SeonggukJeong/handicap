//! 흐름별 도착 순서와 부하기 차례. 모든 부하기가 같은 순서를 계산하고 자기 차례만 보내므로
//! 도착 계산에는 `+ − × ÷ √`만, 차례에는 정수만 쓴다(운영체제가 달라도 비트까지 같다).

use super::{
    FlowSegment, MAX_POINTS, MAX_RATE, MAX_REPEAT, MAX_ROWS, MAX_TOTAL_SECONDS, MAX_TOTAL_SLOTS,
};

/// 초당 `r0`에서 `slope`로 변하는 구간에서 누적 도착이 `delta`가 되는 때(구간 시작부터 초).
///
/// `slope/2·τ² + r0·τ = delta`를 뺄셈으로 자리를 잃지 않는 꼴로 푼다. 오르는·내리는·고른 구간이
/// 같은 식이다. `delta`가 구간 넓이 안이면 판별식은 0 이상이고 `max`는 끝자리 오차만 막는다.
pub(crate) fn ramp_tau(r0: f64, slope: f64, delta: f64, dur: f64) -> f64 {
    // 0에서 오르는 구간의 처음은 0/0이라 따로 답한다.
    if delta <= 0.0 {
        return 0.0;
    }
    let disc = (r0 * r0 + 2.0 * slope * delta).max(0.0);
    (2.0 * delta / (r0 + disc.sqrt())).min(dur)
}

/// 모든 흐름을 더한 한 구간.
struct Segment {
    /// 한 번의 시작부터 이 구간까지의 초.
    t0: f64,
    seconds: f64,
    start: f64,
    slope: f64,
    /// 한 번의 시작부터 이 구간까지의 도착 수.
    before: f64,
    area: f64,
}

/// 한 구간의 흐름 하나.
struct FlowLine {
    start: f64,
    slope: f64,
    /// 한 번의 시작부터 이 구간까지 이 흐름의 도착 수.
    before: f64,
}

/// run 전체의 도착 순서. 도착마다 시작부터의 초와 흐름 번호를 낸다.
///
/// 도착 k는 모든 흐름의 누적 목표가 `k + ½`인 때이고, 흐름은 그때까지의 목표에서 이미 준 수를
/// 뺀 값이 가장 큰 것(같으면 앞)이다. 반복은 펼치지 않는다.
pub struct FlowSchedule {
    segments: Vec<Segment>,
    /// 구간 × 흐름.
    lines: Vec<FlowLine>,
    /// 흐름마다 한 번의 도착 수.
    once: Vec<f64>,
    /// 흐름마다 준 수.
    given: Vec<f64>,
    length: f64,
    area: f64,
    repeat: u32,
    /// 지금 반복과 구간. 앞으로만 간다.
    cycle: u32,
    cursor: usize,
    /// 지금까지 낸 도착 수.
    arrivals: u64,
}

impl FlowSchedule {
    /// `segments`의 흐름 수는 모두 같아야 한다([`check_wire`]).
    pub fn new(segments: &[FlowSegment], repeat: u32) -> Self {
        let flows = segments.first().map_or(0, |s| s.start.len());
        let mut lines = Vec::with_capacity(segments.len() * flows);
        let mut once = vec![0.0; flows];
        let (mut length, mut area) = (0.0, 0.0);
        let segments = segments
            .iter()
            .map(|segment| {
                let sum = segment.sum();
                for (before, (start, end)) in
                    once.iter_mut().zip(segment.start.iter().zip(&segment.end))
                {
                    lines.push(FlowLine {
                        start: *start,
                        slope: (end - start) / sum.seconds,
                        before: *before,
                    });
                    *before += (start + end) / 2.0 * sum.seconds;
                }
                let this = Segment {
                    t0: length,
                    seconds: sum.seconds,
                    start: sum.start,
                    slope: sum.slope,
                    before: area,
                    area: sum.area,
                };
                length += sum.seconds;
                area += sum.area;
                this
            })
            .collect();
        Self {
            segments,
            lines,
            given: vec![0.0; once.len()],
            once,
            length,
            area,
            repeat,
            cycle: 0,
            cursor: 0,
            arrivals: 0,
        }
    }

    /// 지금 구간의 `tau`초에서 가장 모자란 흐름.
    fn neediest(&self, cycle: f64, tau: f64) -> usize {
        let flows = self.once.len();
        let lines = &self.lines[self.cursor * flows..][..flows];
        let mut best = (f64::NEG_INFINITY, 0);
        for (flow, ((line, once), given)) in
            lines.iter().zip(&self.once).zip(&self.given).enumerate()
        {
            let target = cycle * once + line.before + (line.start + 0.5 * line.slope * tau) * tau;
            let lack = target - given;
            if lack > best.0 {
                best = (lack, flow);
            }
        }
        best.1
    }
}

impl Iterator for FlowSchedule {
    type Item = (f64, usize);

    fn next(&mut self) -> Option<(f64, usize)> {
        let m = self.arrivals as f64 + 0.5;
        while self.cycle < self.repeat {
            let cycle = f64::from(self.cycle);
            let local = (m - cycle * self.area).max(0.0);
            while let Some(s) = self.segments.get(self.cursor) {
                if s.area > 0.0 && local <= s.before + s.area {
                    let tau = ramp_tau(s.start, s.slope, local - s.before, s.seconds);
                    let at = cycle * self.length + s.t0 + tau;
                    let flow = self.neediest(cycle, tau);
                    self.given[flow] += 1.0;
                    self.arrivals += 1;
                    return Some((at, flow));
                }
                self.cursor += 1;
            }
            self.cursor = 0;
            self.cycle += 1;
        }
        None
    }
}

/// [`FlowSchedule`] 가운데 한 부하기가 보낼 도착.
///
/// 도착 하나를 맡는 부하기는 그 흐름에서 모자란 몫과 전체에서 모자란 몫의 합이 가장 큰 부하기
/// (같으면 앞)다. 몫은 슬롯 수에 비례한다.
pub struct OwnArrivals {
    schedule: FlowSchedule,
    index: usize,
    /// 부하기마다 슬롯 수와 그 합.
    weights: Vec<i64>,
    weight_sum: i64,
    /// 부하기마다 맡은 수와 그 합.
    owned: Vec<i64>,
    total: i64,
    /// 흐름 × 부하기마다 맡은 수와 흐름마다의 합.
    flow_owned: Vec<i64>,
    flow_total: Vec<i64>,
    /// 만들 때 [`check_wire`]를 통과했는지.
    valid: bool,
}

impl OwnArrivals {
    /// `weights`는 부하기마다의 슬롯 수, `index`는 이 부하기의 자리. [`check_wire`]를 통과하지
    /// 못하는 값이면 `next`를 부르면 안 된다([`Self::fits`]가 거짓이다).
    pub fn new(segments: &[FlowSegment], repeat: u32, weights: &[u32], index: usize) -> Self {
        let schedule = FlowSchedule::new(segments, repeat);
        let flows = schedule.once.len();
        let valid = check_wire(segments, repeat, weights, index, flows);
        let weights: Vec<i64> = weights.iter().map(|w| i64::from(*w)).collect();
        Self {
            valid,
            schedule,
            index,
            weight_sum: weights.iter().sum(),
            owned: vec![0; weights.len()],
            total: 0,
            flow_owned: vec![0; flows * weights.len()],
            flow_total: vec![0; flows],
            weights,
        }
    }

    /// 흐름이 `flows`개인 시나리오를 이 순서로 돌릴 수 있는지.
    pub(crate) fn fits(&self, flows: usize) -> bool {
        self.valid && self.flow_total.len() == flows
    }

    /// 다음 도착(흐름 `flow`)을 맡는 부하기.
    fn assign(&mut self, flow: usize) -> usize {
        let workers = self.weights.len();
        let flow_owned = &mut self.flow_owned[flow * workers..][..workers];
        let turn = self.flow_total[flow] + self.total + 2;
        let mut best = (i64::MIN, 0);
        for (i, ((weight, in_flow), in_all)) in self
            .weights
            .iter()
            .zip(&*flow_owned)
            .zip(&self.owned)
            .enumerate()
        {
            let lack = weight * turn - self.weight_sum * (in_flow + in_all);
            if lack > best.0 {
                best = (lack, i);
            }
        }
        let owner = best.1;
        flow_owned[owner] += 1;
        self.flow_total[flow] += 1;
        self.owned[owner] += 1;
        self.total += 1;
        owner
    }
}

impl Iterator for OwnArrivals {
    type Item = (f64, usize);

    fn next(&mut self) -> Option<(f64, usize)> {
        // 몫이 0이면 차례가 오지 않는다. 순서를 끝까지 훑지 않는다.
        if self.weights[self.index] == 0 {
            return None;
        }
        loop {
            let (at, flow) = self.schedule.next()?;
            if self.assign(flow) == self.index {
                return Some((at, flow));
            }
        }
    }
}

/// 받은 계획으로 [`OwnArrivals`]를 만들 수 있는지. `flows`는 시나리오의 흐름 수(흐름 나누기가
/// 없으면 1).
pub fn check_wire(
    segments: &[FlowSegment],
    repeat: u32,
    weights: &[u32],
    index: usize,
    flows: usize,
) -> bool {
    // 부하기 수는 슬롯 수를 넘지 않는다. 목록을 훑기 전에 본다.
    if weights.len() as u64 > MAX_TOTAL_SLOTS {
        return false;
    }
    let values_ok = |values: &[f64]| {
        values.len() == flows
            && values.iter().all(|v| v.is_finite() && *v >= 0.0)
            && values.iter().sum::<f64>() <= MAX_RATE * MAX_ROWS as f64
    };
    let length: u64 = segments.iter().map(|s| u64::from(s.duration_seconds)).sum();
    let slots: u64 = weights.iter().map(|w| u64::from(*w)).sum();
    (1..=MAX_POINTS).contains(&segments.len())
        && segments
            .iter()
            .all(|s| s.duration_seconds >= 1 && values_ok(&s.start) && values_ok(&s.end))
        && (1..=MAX_REPEAT).contains(&repeat)
        && length * u64::from(repeat) <= MAX_TOTAL_SECONDS
        && index < weights.len()
        && (1..=MAX_TOTAL_SLOTS).contains(&slots)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_tau_at_zero() {
        assert_eq!(ramp_tau(0.0, 5.0, 0.0, 10.0), 0.0);
        assert_eq!(ramp_tau(0.0, 0.0, 0.0, 10.0), 0.0);
    }

    /// 초당 28.3에서 0으로 내려가는 13초의 끝에서 판별식이 -1.1e-13이 된다. 0으로 올리지 않으면
    /// `√`가 NaN이라 답이 `dur`이 된다.
    #[test]
    fn ramp_tau_lifts_a_negative_discriminant() {
        let (r0, dur) = (28.3, 13.0);
        let (slope, delta) = (-r0 / dur, 183.95);
        assert!(r0 * r0 + 2.0 * slope * delta < 0.0);
        assert!(delta <= r0 / 2.0 * dur);
        let tau = ramp_tau(r0, slope, delta, dur);
        assert_eq!(tau.to_bits(), 12.999999999999998f64.to_bits(), "{tau}");
    }

    #[test]
    fn repeat_does_not_grow_the_schedule() {
        let segments = [
            FlowSegment {
                duration_seconds: 2,
                start: vec![1.0, 0.0, 3.0],
                end: vec![0.0, 2.0, 3.0],
            },
            FlowSegment {
                duration_seconds: 1,
                start: vec![5.0, 0.0, 0.0],
                end: vec![5.0, 1.0, 0.0],
            },
        ];
        let sizes = |repeat: u32| {
            let mut s = FlowSchedule::new(&segments, repeat);
            assert!(s.by_ref().count() > 0);
            [
                s.segments.capacity(),
                s.lines.capacity(),
                s.once.capacity(),
                s.given.capacity(),
            ]
        };
        assert_eq!(sizes(1), sizes(1_000));
    }
}
