use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use handicap_verify::cases::{Suite, attach_counts, suite};
use handicap_verify::driver::{
    AttachOptions, Bounds, SlotState, SuiteResult, Target, ToolPlan, check_controller_url,
    echo_text, run_suite_with,
};
use handicap_verify::exports::exports_csv;
use handicap_verify::report::{
    all_pass, largest_lines, raw_json, render_html, requests_csv, stall_line, summary_line,
    tools_line,
};
use handicap_verify::tools::ToolKind;
use handicap_verify::tools_proc::ScratchDir;
use handicap_verify::tools_run::{KILL_FAILED_PROBE, NOT_RUNNABLE, probe_tool};

#[derive(Clone, Copy, ValueEnum)]
enum SuiteArg {
    Full,
    Short,
    Print,
    Tools,
}

/// Handicap의 측정값을 정답 서버가 직접 기록한 값과 맞대어 보고서를 만든다.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// 컨트롤러 실행 파일(띄우기 방식). --worker-bin과 함께 쓴다.
    #[arg(long, requires = "worker_bin", conflicts_with = "controller")]
    spawn: Option<PathBuf>,
    /// 워커 실행 파일의 절대 경로(띄우기 방식).
    #[arg(long, requires = "spawn")]
    worker_bin: Option<PathBuf>,
    /// 이미 돌고 있는 Handicap의 REST 주소(붙기 방식). 이 PC(루프백) 주소만 받는다.
    #[arg(long)]
    controller: Option<String>,
    /// 루프백이 아닌 --controller 주소도 받는다. run이 다른 PC의 부하기에서 돌 수 있다.
    #[arg(long, requires = "controller")]
    allow_remote_controller: bool,
    /// 풀 모드 Handicap에도 붙는다. run이 다른 PC의 부하기에 맡겨질 수 있다.
    #[arg(long, requires = "controller")]
    allow_pool: bool,
    /// 시험 묶음.
    #[arg(long, value_enum, default_value = "full")]
    suite: SuiteArg,
    /// 결과 폴더. 기본은 verify-report/<UTC yyyyMMdd-HHmmss>.
    #[arg(long)]
    out: Option<PathBuf>,
    /// 시험별 요청 기록을 requests-<시험 id>.csv로 함께 쓴다.
    #[arg(long)]
    dump_requests: bool,
    /// 시험별로 내보낸 파일과 리포트를 맞댄 칸을 exports-<시험 id>.csv로 함께 쓴다.
    #[arg(long)]
    dump_exports: bool,
    /// 경계 피하기 여유(ms).
    #[arg(long, hide = true, value_parser = clap::value_parser!(u32).range(1..=250))]
    edge_margin_ms: Option<u32>,
    /// 이 id의 시험 하나만 돌린다.
    #[arg(long, hide = true)]
    only: Option<String>,
    /// k6 실행 파일(도구 견주기 판). 안 주면 PATH에서 찾는다.
    #[arg(long)]
    k6_bin: Option<PathBuf>,
    /// JMeter의 bin/jmeter(도구 견주기 판). 안 주면 PATH에서 찾는다. Java가 있어야 한다.
    #[arg(long)]
    jmeter_bin: Option<PathBuf>,
}

const USAGE_EXIT: u8 = 2;
const INTERRUPTED_EXIT: u8 = 130;

#[tokio::main]
async fn main() -> ExitCode {
    handicap_verify::xlsx_read::install_quiet_panic_hook();
    let args = Args::parse();
    let kind = match args.suite {
        SuiteArg::Full => Suite::Full,
        SuiteArg::Short => Suite::Short,
        SuiteArg::Print => Suite::Print,
        SuiteArg::Tools => Suite::Tools,
    };

    if kind == Suite::Tools && (args.allow_remote_controller || args.allow_pool) {
        eprintln!(
            "도구 견주기 판은 --allow-remote-controller·--allow-pool과 함께 쓸 수 없다(다른 PC의 부하기는 이 PC의 정답 서버에 닿지 못한다)."
        );
        return ExitCode::from(USAGE_EXIT);
    }
    if args.k6_bin.is_some() && kind != Suite::Tools {
        eprintln!("--k6-bin은 --suite tools와만 쓴다.");
        return ExitCode::from(USAGE_EXIT);
    }
    if args.jmeter_bin.is_some() && kind != Suite::Tools {
        eprintln!("--jmeter-bin은 --suite tools와만 쓴다.");
        return ExitCode::from(USAGE_EXIT);
    }

    if let Some(only) = &args.only
        && !suite(kind).iter().any(|c| c.id == only)
    {
        eprintln!("이 판에 시험 {}이(가) 없음", echo_text(only.as_bytes()));
        return ExitCode::from(USAGE_EXIT);
    }

    let mut intr = std::pin::pin!(interrupted());

    let tools = if kind == Suite::Tools {
        // 판 번호 묻기(도구마다 최대 `PROBE_LIMIT`)도 끊을 수 있게 한다 — 끊기면 future가 버려져 임시 폴더와 도구가 정리된다.
        let planned = tokio::select! {
            r = async {
                let k6 = plan_tool(ToolKind::K6, "k6-bin", args.k6_bin.as_deref()).await?;
                let jmeter =
                    plan_tool(ToolKind::JMeter, "jmeter-bin", args.jmeter_bin.as_deref()).await?;
                Ok::<_, u8>(vec![(ToolKind::K6, k6), (ToolKind::JMeter, jmeter)])
            } => Some(r),
            _ = &mut intr => None,
        };
        match planned {
            Some(Ok(plans)) => Some(plans),
            Some(Err(code)) => return ExitCode::from(code),
            None => {
                eprintln!("중단됨");
                return ExitCode::from(INTERRUPTED_EXIT);
            }
        }
    } else {
        None
    };

    let connect = async {
        let target = match (&args.spawn, &args.worker_bin, &args.controller) {
            (Some(controller), Some(worker), None) => Target::spawn(controller, worker).await,
            (None, None, Some(base)) => {
                if let Err(e) = check_controller_url(base, args.allow_remote_controller) {
                    eprintln!("{e}");
                    return Err(USAGE_EXIT);
                }
                if args.allow_remote_controller {
                    eprintln!(
                        "--allow-remote-controller: 이 PC가 아닌 Handicap에도 붙는다. run이 다른 PC의 부하기에서 돌 수 있고, 그 run의 결과는 이 검사의 범위 밖이다."
                    );
                }
                if args.allow_pool {
                    eprintln!(
                        "--allow-pool: 풀 모드 Handicap에도 붙는다. run이 다른 PC의 부하기에 맡겨질 수 있고, 그 run의 결과는 이 검사의 범위 밖이다."
                    );
                }
                let mut specs = suite(kind);
                if let Some(only) = &args.only {
                    specs.retain(|c| c.id == only);
                }
                let (scenarios, runs) = attach_counts(&specs);
                eprintln!(
                    "붙을 대상: {base} — 시나리오를 최대 {scenarios}개, run을 최대 {runs}개 만든다(지우지 않는다). 비교 시험은 만든 시나리오를 고친다."
                );
                let opts = AttachOptions {
                    allow_remote: args.allow_remote_controller,
                    allow_pool: args.allow_pool,
                };
                Target::attach_with(base, opts).await
            }
            _ => {
                eprintln!(
                    "--spawn <컨트롤러> --worker-bin <워커> 또는 --controller <주소> 중 하나를 준다."
                );
                return Err(USAGE_EXIT);
            }
        };
        Ok(target)
    };
    // 대상을 띄우는 동안(컨트롤러가 뜨기를 최대 30초씩 기다린다)도 끊을 수 있다 — future가 버려지면
    // 띄우던 컨트롤러와 임시 폴더는 `Target`의 `Drop`이 정리한다.
    let connected = tokio::select! {
        r = connect => Some(r),
        _ = &mut intr => None,
    };
    let target = match connected {
        Some(Ok(Ok(t))) => t,
        Some(Ok(Err(e))) => {
            eprintln!("대상에 붙지 못함: {e:#}");
            return ExitCode::from(USAGE_EXIT);
        }
        Some(Err(code)) => return ExitCode::from(code),
        None => {
            eprintln!("중단됨");
            return ExitCode::from(INTERRUPTED_EXIT);
        }
    };

    let bounds = Bounds {
        edge_margin_ms: args.edge_margin_ms,
        only: args.only.clone(),
        drop_reports: true,
        dump_exports: args.dump_exports,
        tools,
        ..Default::default()
    };
    // select!가 끝나면 진 쪽 future(target을 빌린 시험 묶음)는 이미 버려져 있다.
    let finished = tokio::select! {
        r = run_suite_with(&target, kind, args.dump_requests, &bounds) => Some(r),
        _ = &mut intr => None,
    };
    let Some(result) = finished else {
        let slot = target.in_flight();
        let may_exist = slot.unaccounted() || slot.state() == SlotState::Creating;
        if let Some(stopped) = target.stop_in_flight().await
            && !stopped
        {
            eprintln!("진행 중인 run을 멈추지 못함(대상에서 확인 필요)");
        }
        if may_exist && target.attached {
            eprintln!("run이 만들어졌을 수 있음 — 대상에서 직접 확인");
        }
        // 띄우기 방식은 여기서 컨트롤러를 끝내고 임시 폴더를 지운다.
        drop(target);
        eprintln!("중단됨");
        return ExitCode::from(INTERRUPTED_EXIT);
    };
    let mut result = match result {
        Ok(r) => r,
        Err(e) => {
            eprintln!("시험을 돌리지 못함: {e:#}");
            return ExitCode::from(USAGE_EXIT);
        }
    };
    drop(target);

    let out = args.out.unwrap_or_else(|| {
        PathBuf::from("verify-report").join(chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string())
    });
    println!("{}", summary_line(&result));
    if let Some(line) = stall_line(&result) {
        println!("{line}");
    }
    if let Some(line) = tools_line(&result) {
        println!("{line}");
        for l in largest_lines(&result) {
            println!("{l}");
        }
    }
    if let Err(e) = write_outputs(&out, &mut result) {
        eprintln!("결과를 쓰지 못함: {e:#}");
        return ExitCode::from(USAGE_EXIT);
    }
    println!("보고서: {}", out.join("report.html").display());
    if all_pass(&result) {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// 도구를 쓸 수 있는지 본다. `--{flag}`를 줬는데 쓸 수 없으면 사용법 오류(종료 코드). 판 번호를 묻다가 띄운 프로세스를
/// 끝내지 못했으면 경로를 줬든 PATH에서 찾았든 종료 코드 1로 끝낸다(run을 만들기 전이고 뒤 도구는 묻지 않는다).
async fn plan_tool(
    kind: ToolKind,
    flag: &str,
    given: Option<&std::path::Path>,
) -> Result<ToolPlan, u8> {
    let title = kind.title();
    let resolved = match given {
        Some(p) => match std::fs::canonicalize(p) {
            Ok(abs) => Some(abs),
            Err(_) => {
                eprintln!("--{flag}으로 준 {title}를 쓸 수 없음: {NOT_RUNNABLE}");
                return Err(USAGE_EXIT);
            }
        },
        None => None,
    };
    let scratch = match ScratchDir::create() {
        Ok(s) => s,
        Err(_) => {
            eprintln!("도구용 임시 폴더를 만들지 못함");
            return Err(USAGE_EXIT);
        }
    };
    match probe_tool(kind, resolved.as_deref(), scratch.path()).await {
        Ok(bin) => Ok(ToolPlan::Use(bin)),
        Err(why) if why == KILL_FAILED_PROBE => {
            eprintln!(
                "{title}의 판 번호를 묻다가 띄운 프로세스를 끝내지 못함. 남은 프로세스를 확인한 뒤 다시 돌린다."
            );
            Err(1)
        }
        Err(why) if given.is_some() => {
            eprintln!("--{flag}으로 준 {title}를 쓸 수 없음: {why}");
            Err(USAGE_EXIT)
        }
        Err(why) => Ok(ToolPlan::Skip(why)),
    }
}

/// Ctrl-C, 유닉스에서는 SIGTERM·SIGHUP도. 도구 프로세스는 자기 묶음에 있어 이 프로세스가 신호로 그냥
/// 죽으면 `Drop`이 돌지 않아 남는다. 신호 처리기를 만들지 못하면 그 신호만 빼고 듣는다.
///
/// 처리기는 이 함수를 부르는 순간 깔린다(돌려준 future를 처음 poll할 때가 아니다) — 신호 듣기는 만든 뒤에
/// 온 신호만 보므로, 한 번 만든 future를 끝까지 같이 써야 그 사이에 온 신호가 버려지지 않는다.
#[cfg(unix)]
fn interrupted() -> impl std::future::Future<Output = ()> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut int = signal(SignalKind::interrupt()).ok();
    let mut term = signal(SignalKind::terminate()).ok();
    let mut hup = signal(SignalKind::hangup()).ok();
    async fn next(s: &mut Option<tokio::signal::unix::Signal>) {
        match s {
            Some(s) => {
                s.recv().await;
            }
            None => std::future::pending().await,
        }
    }
    async move {
        tokio::select! {
            _ = next(&mut int) => {}
            _ = next(&mut term) => {}
            _ = next(&mut hup) => {}
        }
    }
}

#[cfg(not(unix))]
fn interrupted() -> impl std::future::Future<Output = ()> {
    async {
        let _ = tokio::signal::ctrl_c().await;
    }
}

fn write_outputs(out: &std::path::Path, result: &mut SuiteResult) -> anyhow::Result<()> {
    std::fs::create_dir_all(out)?;
    for c in &mut result.cases {
        let checks = std::mem::take(&mut c.export_checks);
        if !checks.is_empty() {
            std::fs::write(
                out.join(format!("exports-{}.csv", c.id)),
                exports_csv(&checks),
            )?;
        }
        if let Some(tools) = &mut c.tools {
            for run in &mut tools.runs {
                if let Some(log) = run.log.take() {
                    std::fs::write(
                        out.join(format!("requests-{}-{}.csv", c.id, run.kind.name())),
                        requests_csv(&log),
                    )?;
                }
            }
        }
        if let Some(log) = c.log.take() {
            std::fs::write(
                out.join(format!("requests-{}.csv", c.id)),
                requests_csv(&log),
            )?;
        }
    }
    std::fs::write(out.join("report.html"), render_html(result))?;
    std::fs::write(
        out.join("raw.json"),
        serde_json::to_string_pretty(&raw_json(result))?,
    )?;
    Ok(())
}
