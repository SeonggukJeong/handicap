//! 요청별 목표의 도착 순서와 부하기 차례 (request-mix A2, ADR-0073).

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::hint::black_box;
use std::time::Instant;

use handicap_engine::request_mix::{
    FlowSchedule, FlowSegment, MAX_RATE, MAX_REPEAT, MAX_ROWS, MAX_TOTAL_SECONDS, MAX_TOTAL_SLOTS,
    OwnArrivals, check_wire,
};

fn seg(duration_seconds: u32, start: &[f64], end: &[f64]) -> FlowSegment {
    FlowSegment {
        duration_seconds,
        start: start.to_vec(),
        end: end.to_vec(),
    }
}

/// 60초 동안 값이 그대로인 순서.
fn steady(starts: &[f64]) -> Vec<FlowSegment> {
    vec![seg(60, starts, starts)]
}

/// 승인 목업의 경마 예시. 흐름 = 목록·배당률·구매·결과.
fn race() -> Vec<FlowSegment> {
    let points = [
        [40.0, 40.0, 5.0, 5.0],
        [40.0, 60.0, 20.0, 10.0],
        [40.0, 100.0, 150.0, 40.0],
        [40.0, 120.0, 300.0, 80.0],
        [40.0, 30.0, 0.0, 60.0],
    ];
    [300, 240, 60, 60]
        .into_iter()
        .zip(points.windows(2))
        .map(|(d, p)| seg(d, &p[0], &p[1]))
        .collect()
}

/// 흐름 50 · 1초 구간 100개, 흐름마다 초당 0–0.16.
fn small_rates() -> Vec<FlowSegment> {
    let at = |k: usize| -> Vec<f64> {
        (0..50)
            .map(|f| ((f * 7 + k * 13) % 17) as f64 * 0.01)
            .collect()
    };
    (0..100).map(|k| seg(1, &at(k), &at(k + 1))).collect()
}

/// 한 번에 흐름마다 시작할 수.
fn once(segments: &[FlowSegment]) -> Vec<f64> {
    (0..segments[0].start.len())
        .map(|f| {
            segments
                .iter()
                .map(|s| (s.start[f] + s.end[f]) / 2.0 * f64::from(s.duration_seconds))
                .sum()
        })
        .collect()
}

/// 시작부터 `at`초까지 흐름마다 시작할 수.
fn target_until(segments: &[FlowSegment], repeat: u32, at: f64) -> Vec<f64> {
    let length: f64 = segments.iter().map(|s| f64::from(s.duration_seconds)).sum();
    let cycle = (at / length).floor().min(f64::from(repeat - 1));
    let mut total: Vec<f64> = once(segments).iter().map(|a| a * cycle).collect();
    let mut left = at - cycle * length;
    for s in segments {
        let seconds = f64::from(s.duration_seconds);
        let t = left.clamp(0.0, seconds);
        for (total, (a, b)) in total.iter_mut().zip(s.start.iter().zip(&s.end)) {
            *total += a * t + (b - a) / seconds * t * t / 2.0;
        }
        left -= seconds;
    }
    total
}

struct Arrival {
    at: f64,
    flow: usize,
    worker: usize,
}

/// 부하기마다 따로 구한 자기 차례를 시각 순서로 합친다.
fn union(segments: &[FlowSegment], repeat: u32, weights: &[u32]) -> Vec<Arrival> {
    let mut workers: Vec<_> = (0..weights.len())
        .map(|i| OwnArrivals::new(segments, repeat, weights, i).peekable())
        .collect();
    let mut all = Vec::new();
    loop {
        let mut first: Option<(f64, usize)> = None;
        for (i, w) in workers.iter_mut().enumerate() {
            if let Some(&(at, _)) = w.peek() {
                if first.is_none_or(|(best, _)| at < best) {
                    first = Some((at, i));
                }
            }
        }
        let Some((_, worker)) = first else {
            return all;
        };
        let (at, flow) = workers[worker].next().unwrap();
        all.push(Arrival { at, flow, worker });
    }
}

#[test]
fn race_twice_is_exact() {
    let segments = race();
    let mut given = [0u64; 4];
    let mut last = 0.0;
    for (at, flow) in FlowSchedule::new(&segments, 2) {
        assert!(at >= last, "{at} < {last}");
        last = at;
        given[flow] += 1;
        let over = given[flow] as f64 - target_until(&segments, 2, at)[flow];
        assert!(over < 1.0, "흐름 {flow}이 {at}초에 {over}번 넘침");
    }
    assert_eq!(given, [52_800, 90_600, 93_300, 32_100]);
    assert_eq!(given.iter().sum::<u64>(), 268_800);
    assert!(last < 1320.0, "{last}");
}

#[test]
fn workers_union_equals_one() {
    let segments = race();
    let bits = |at: f64, flow: usize| (at.to_bits(), flow);
    let whole: Vec<_> = FlowSchedule::new(&segments, 2)
        .map(|(at, flow)| bits(at, flow))
        .collect();
    for weights in [
        &[1][..],
        &[1, 1],
        &[3, 3, 4],
        &[7, 1, 9, 3, 5, 2, 8, 4, 6, 10],
    ] {
        let all = union(&segments, 2, weights);
        assert!(
            all.iter()
                .map(|a| bits(a.at, a.flow))
                .eq(whole.iter().copied()),
            "{weights:?}"
        );
        if weights == [3, 3, 4] {
            let mut counts = [0; 3];
            for a in &all {
                counts[a.worker] += 1;
            }
            assert_eq!(counts, [80_640, 80_640, 107_520]);
        }
    }
}

/// 응답이 늘 100ms일 때 빈 슬롯이 없어 버린 시작 수.
fn drops(all: &[Arrival], slots: &[u32]) -> usize {
    let mut busy: Vec<BinaryHeap<Reverse<u64>>> = vec![BinaryHeap::new(); slots.len()];
    let mut dropped = 0;
    for a in all {
        let now = (a.at * 1e6) as u64;
        let busy = &mut busy[a.worker];
        while busy.peek().is_some_and(|end| end.0 <= now) {
            busy.pop();
        }
        if busy.len() < slots[a.worker] as usize {
            busy.push(Reverse(now + 100_000));
        } else {
            dropped += 1;
        }
    }
    dropped
}

#[test]
fn no_drops_in_the_five_cases() {
    let uneven = [8.0, 19.0, 18.0, 5.0, 12.0, 20.0, 16.0, 21.0, 19.0, 3.0];
    let cases = [
        (vec![10.0; 50], [25, 25, 25], 30_000),
        (vec![15.0; 20], [15, 15, 15], 18_000),
        (uneven.to_vec(), [8, 7, 7], 8_460),
        (vec![10.0; 50], [24, 24, 32], 30_000),
        (vec![10.0; 12], [14, 10, 2], 7_200),
    ];
    let got: Vec<_> = cases
        .iter()
        .map(|(starts, slots, _)| {
            let all = union(&steady(starts), 1, slots);
            (all.len(), drops(&all, slots))
        })
        .collect();
    let want: Vec<_> = cases.iter().map(|(_, _, n)| (*n, 0)).collect();
    assert_eq!(got, want, "(시작, 버림)");
}

#[test]
fn shares_stay_close() {
    let slots = [24u32, 24, 32];
    let share = slots.map(|w| f64::from(w) / 80.0);
    let mut total = 0.0;
    let mut by_worker = [0.0; 3];
    let mut flow_total = [0.0; 50];
    let mut by_flow = [[0.0; 3]; 50];
    let (mut worst, mut worst_flow) = (0.0f64, 0.0f64);
    for a in union(&steady(&[10.0; 50]), 1, &slots) {
        total += 1.0;
        by_worker[a.worker] += 1.0;
        flow_total[a.flow] += 1.0;
        by_flow[a.flow][a.worker] += 1.0;
        for i in 0..3 {
            worst = worst.max((by_worker[i] - share[i] * total).abs());
            let flow_share = share[i] * flow_total[a.flow];
            worst_flow = worst_flow.max((by_flow[a.flow][i] - flow_share).abs());
        }
    }
    println!("몫 오차: 전체 {worst:.2} · 흐름별 {worst_flow:.2}");
    assert!(
        worst < 2.0 && worst_flow < 3.0,
        "몫 오차: 전체 {worst} · 흐름별 {worst_flow}"
    );
}

#[test]
fn long_repeat_is_exact() {
    let segments = small_rates();
    let mut given = vec![0u64; 50];
    for (_, flow) in FlowSchedule::new(&segments, 1_000) {
        given[flow] += 1;
    }
    let want: Vec<f64> = once(&segments).iter().map(|a| a * 1_000.0).collect();
    let area: f64 = want.iter().sum();
    assert_eq!(given.iter().sum::<u64>(), area.round() as u64, "{area}");
    for (flow, (got, want)) in given.iter().zip(&want).enumerate() {
        let off = (*got as f64 - want).abs();
        assert!(off <= 4.0, "흐름 {flow}: {got}, 목표 {want}");
    }
}

#[test]
fn zero_weight_owner_returns_none_at_once() {
    let segments = [seg(1_000_000, &[1e6], &[1e6])];
    assert_eq!(OwnArrivals::new(&segments, 1, &[1, 0], 1).next(), None);
    let first = OwnArrivals::new(&segments, 1, &[1, 0], 0).next();
    assert_eq!(first, Some((0.5e-6, 0)));
}

#[test]
fn all_zero_has_no_arrivals() {
    let segments = [seg(1, &[0.0, 0.0], &[0.0, 0.0])];
    let mut schedule = FlowSchedule::new(&segments, MAX_REPEAT);
    assert_eq!(schedule.next(), None);
    assert_eq!(schedule.next(), None);
}

#[test]
fn check_wire_rejects() {
    let good = || {
        vec![
            seg(2, &[1.0, 0.0], &[0.0, 2.5]),
            seg(1, &[3.0, 0.0], &[0.0, 0.0]),
        ]
    };
    let max = MAX_TOTAL_SLOTS as u32;
    let long = MAX_TOTAL_SECONDS as u32;
    let zero = [0.0, 0.0];

    assert!(check_wire(&good(), 1, &[1], 0, 2));
    assert!(check_wire(&good(), MAX_REPEAT, &[max - 1, 0, 1], 2, 2));
    assert!(check_wire(&vec![seg(1, &zero, &zero); 100], 1, &[1], 0, 2));
    assert!(check_wire(&[seg(long, &zero, &zero)], 1, &[1], 0, 2));
    let mut workers = vec![0; MAX_TOTAL_SLOTS as usize];
    workers[0] = 1;
    assert!(check_wire(&good(), 1, &workers, 0, 2), "부하기 수가 상한");
    workers.push(0);
    assert!(
        !check_wire(&good(), 1, &workers, 0, 2),
        "부하기 수가 상한보다 1 큼"
    );

    let most = MAX_RATE * MAX_ROWS as f64;
    let split = [most / 2.0, most / 2.0];
    assert!(check_wire(&[seg(1, &[most, 0.0], &split)], 1, &[1], 0, 2));
    let over = [most / 2.0, most / 2.0 + 1.0];
    for (what, bad) in [
        ("1e300", [1e300, 0.0]),
        ("합이 무한", [f64::MAX, f64::MAX]),
        ("합이 상한보다 1 큼", over),
    ] {
        for segment in [seg(1, &bad, &zero), seg(1, &zero, &bad)] {
            assert!(!check_wire(&[segment], 1, &[1], 0, 2), "{what}");
        }
    }

    let bad_value = |v: f64| {
        let mut in_start = good();
        in_start[1].start[1] = v;
        let mut in_end = good();
        in_end[0].end[0] = v;
        [in_start, in_end]
    };
    for (what, v) in [
        ("NaN", f64::NAN),
        ("무한", f64::INFINITY),
        ("음의 무한", f64::NEG_INFINITY),
        ("음수", -0.1),
    ] {
        for segments in bad_value(v) {
            assert!(!check_wire(&segments, 1, &[1], 0, 2), "{what}");
        }
    }

    let one = |s: FlowSegment| vec![s];
    for (what, segments, repeat, weights, index, flows) in [
        ("구간 없음", vec![], 1, vec![1], 0, 2),
        (
            "구간 101개",
            vec![seg(1, &zero, &zero); 101],
            1,
            vec![1],
            0,
            2,
        ),
        ("흐름 수 다름", good(), 1, vec![1], 0, 3),
        ("start만 짧음", one(seg(1, &[1.0], &zero)), 1, vec![1], 0, 2),
        ("end만 짧음", one(seg(1, &zero, &[1.0])), 1, vec![1], 0, 2),
        ("길이 0", one(seg(0, &zero, &zero)), 1, vec![1], 0, 2),
        (
            "전체 길이",
            one(seg(long + 1, &zero, &zero)),
            1,
            vec![1],
            0,
            2,
        ),
        (
            "길이 × 반복",
            one(seg(long / 2 + 1, &zero, &zero)),
            2,
            vec![1],
            0,
            2,
        ),
        (
            "길이의 합",
            vec![seg(u32::MAX, &zero, &zero); 2],
            1,
            vec![1],
            0,
            2,
        ),
        ("반복 0", good(), 0, vec![1], 0, 2),
        ("반복 1,001", good(), MAX_REPEAT + 1, vec![1], 0, 2),
        ("몫 없음", good(), 1, vec![], 0, 2),
        ("몫 합 0", good(), 1, vec![0, 0], 0, 2),
        ("몫 합 10,001", good(), 1, vec![max, 1], 0, 2),
        (
            "몫 합이 u32를 넘음",
            good(),
            1,
            vec![u32::MAX, u32::MAX],
            0,
            2,
        ),
        ("index 밖", good(), 1, vec![1, 1], 2, 2),
    ] {
        assert!(
            !check_wire(&segments, repeat, &weights, index, flows),
            "{what}"
        );
    }
}

/// `cargo test -p handicap-engine --release --test request_mix_schedule order_cost -- --ignored --nocapture`
#[test]
#[ignore = "release로 손으로 잰다"]
fn order_cost() {
    let segments = small_rates();
    for workers in [1usize, 3, 64, 256] {
        // 마지막 부하기가 받는 것은 일부여도 모든 도착의 차례를 계산한다.
        let weights = vec![(MAX_TOTAL_SLOTS as usize / workers) as u32; workers];
        let arrivals = FlowSchedule::new(&segments, 1_000).count();
        let best = (0..5)
            .map(|_| {
                let started = Instant::now();
                black_box(OwnArrivals::new(&segments, 1_000, &weights, workers - 1).count());
                started.elapsed().as_nanos() as f64 / arrivals as f64
            })
            .fold(f64::INFINITY, f64::min);
        println!("부하기 {workers}대: 도착당 {best:.0} ns ({arrivals}번)");
    }
}
