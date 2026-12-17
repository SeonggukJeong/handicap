//! 준비 구간을 부하 밖에서 한 번 실행한다(컨트롤러가 부하 전에 K번 부른다).
//!
//! 판정은 부하가 쓰는 `run_section` 그대로다. 받은 `Set-Cookie`는 `RecordingJar`가 적어 두고,
//! 클라이언트(와 그 연결)는 실행마다 새로 만들지 않고 돌려쓴다. 값·쿠키·주소는 로그·오류 글·
//! `Debug`에 싣지 않는다.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rand::SeedableRng;
use rand::rngs::StdRng;
use reqwest::cookie::{CookieStore, Jar};
use reqwest::header::HeaderValue;
use tokio_util::sync::CancellationToken;

use crate::error::{EngineError, Result};
use crate::executor::VuClient;
use crate::latency_basis::LatencyBasis;
use crate::reqgen::{ReqGen, RequestGenPlan};
use crate::run_clock::RunClock;
use crate::scenario::Scenario;
use crate::section::{
    Section, SectionRun, SectionStats, SectionStepStat, SharedSectionStats, run_section,
};
use crate::setup_bundle::SetCookie;

/// 받은 `Set-Cookie` 헤더를 순서대로 적고 안쪽 `Jar`에 그대로 넘기는 쿠키 통.
#[derive(Default)]
pub(crate) struct RecordingJar {
    state: Mutex<JarState>,
}

#[derive(Default)]
struct JarState {
    jar: Jar,
    recorded: Vec<SetCookie>,
}

impl RecordingJar {
    /// 적은 목록을 꺼내면서 안쪽 `Jar`도 빈 것으로 바꾼다.
    pub(crate) fn take(&self) -> Vec<SetCookie> {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.jar = Jar::default();
        std::mem::take(&mut st.recorded)
    }
}

impl CookieStore for RecordingJar {
    fn set_cookies(
        &self,
        cookie_headers: &mut dyn Iterator<Item = &HeaderValue>,
        url: &reqwest::Url,
    ) {
        let headers: Vec<HeaderValue> = cookie_headers.cloned().collect();
        let mut recorded_url = url.clone();
        let _ = recorded_url.set_username("");
        let _ = recorded_url.set_password(None);
        recorded_url.set_query(None);
        recorded_url.set_fragment(None);
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        for h in &headers {
            st.recorded.push(SetCookie {
                url: recorded_url.to_string(),
                header: h.as_bytes().to_vec(),
            });
        }
        st.jar.set_cookies(&mut headers.iter(), url);
    }

    fn cookies(&self, url: &reqwest::Url) -> Option<HeaderValue> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .jar
            .cookies(url)
    }
}

/// 준비 한 번의 결과. `Debug`를 파생하지 않는다(값·쿠키가 들어 있다).
pub enum SetupRunOutcome {
    Done {
        extracted: BTreeMap<String, String>,
        cookies: Vec<SetCookie>,
    },
    Failed(EngineError),
    Cancelled,
}

type Pair = (VuClient, Option<Arc<RecordingJar>>);

pub struct SetupRunner {
    scenario: Arc<Scenario>,
    env: BTreeMap<String, String>,
    http_timeout: Duration,
    connect_timeout: Option<Duration>,
    plan: Option<Arc<RequestGenPlan>>,
    /// 쉬는 클라이언트·쿠키 통 짝. 잠금은 꺼내고 돌려놓는 순간에만 쥐고 `.await`를 넘기지 않는다.
    pool: Mutex<Vec<Pair>>,
    stats: SharedSectionStats,
}

impl SetupRunner {
    pub fn new(
        scenario: Arc<Scenario>,
        env: BTreeMap<String, String>,
        http_timeout: Duration,
        connect_timeout: Option<Duration>,
        basis: LatencyBasis,
    ) -> Self {
        let plan = RequestGenPlan::build(&scenario);
        Self {
            scenario,
            env,
            http_timeout,
            connect_timeout,
            plan,
            pool: Mutex::new(Vec::new()),
            stats: Arc::new(Mutex::new(SectionStats::with_basis(
                basis,
                RunClock::default(),
            ))),
        }
    }

    /// k번째(0부터) 준비 실행. `${vu_id}` = k, `${iter_id}` = 0. `injected`가 시나리오 변수와
    /// 요청 단위 생성 변수를 덮는다. 실패·취소한 실행의 클라이언트는 돌려놓지 않고 버린다
    /// (호출자가 이 future를 버려도 같다).
    pub async fn run_once(
        &self,
        k: u32,
        injected: &BTreeMap<String, String>,
        cancel: &CancellationToken,
    ) -> Result<SetupRunOutcome> {
        let pair = self.pool.lock().unwrap_or_else(|e| e.into_inner()).pop();
        let (client, jar) = match pair {
            Some(p) => p,
            None => VuClient::recording(
                self.scenario.cookie_jar,
                self.http_timeout,
                self.connect_timeout,
            )?,
        };
        let mut gen_rng = StdRng::from_entropy();
        let mut think_rng = StdRng::from_entropy();
        let mut vars = crate::genvars::seed_iter_vars(&self.scenario.variables, &mut gen_rng);
        let mut req = self
            .plan
            .as_ref()
            .map(|p| ReqGen::new(p.clone(), &mut gen_rng));
        for (name, value) in injected {
            vars.insert(name.clone(), value.clone());
        }
        if let Some(rg) = req.as_mut() {
            rg.mark_written(injected.keys());
        }
        let run = run_section(
            Section::Setup,
            self.scenario.setup_steps(),
            &client,
            &mut vars,
            &self.env,
            k,
            0,
            Instant::now() + Duration::from_secs(86_400),
            cancel,
            &mut think_rng,
            self.scenario.default_think_time,
            &mut req,
            &self.stats,
        )
        .await?;
        match run {
            SectionRun::Done(extracted) => {
                let cookies = jar.as_ref().map(|j| j.take()).unwrap_or_default();
                self.pool
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push((client, jar));
                Ok(SetupRunOutcome::Done { extracted, cookies })
            }
            SectionRun::Failed(e) => Ok(SetupRunOutcome::Failed(e)),
            SectionRun::Aborted => Ok(SetupRunOutcome::Cancelled),
            // 기한은 실행마다 24시간이라 닿지 않는다. 취소로 바꾸면 사용자의 중단으로 읽힌다.
            SectionRun::Deadline => Err(EngineError::Aborted),
        }
    }

    /// 여러 실행의 스텝 통계를 합쳐 꺼내고 비운다.
    pub fn take_step_stats(&self) -> Vec<SectionStepStat> {
        self.stats
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain()
            .0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::{CookieJarMode, Step};
    use crate::template::TemplateContext;
    use wiremock::matchers::{any, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn recorded_url_has_no_userinfo_or_query() {
        let jar = RecordingJar::default();
        let url = reqwest::Url::parse("http://u:p@h/x?t=1#f").unwrap();
        let h = HeaderValue::from_static("a=1; Path=/");
        jar.set_cookies(&mut std::iter::once(&h), &url);
        let got = jar.take();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].url, "http://h/x");
        assert_eq!(got[0].header, b"a=1; Path=/".to_vec());
    }

    async fn get(client: &VuClient, base: &str, p: &str) {
        let yaml = format!(
            "version: 1\nname: t\nsteps:\n  - {{ id: \"01HX0000000000000000000001\", name: s, type: http, request: {{ method: GET, url: \"{base}{p}\" }}, assert: [{{ status: any }}] }}\n"
        );
        let sc = Scenario::from_yaml(&yaml).unwrap();
        let Some(Step::Http(h)) = sc.steps.into_iter().next() else {
            unreachable!()
        };
        let (vars, env) = (BTreeMap::new(), BTreeMap::new());
        let ctx = TemplateContext {
            vars: &vars,
            env: &env,
            vu_id: 0,
            iter_id: 0,
            loop_index: None,
        };
        crate::executor::execute_step(client, &h, &ctx)
            .await
            .unwrap();
    }

    fn cookie_sets(server_reqs: &[wiremock::Request], p: &str) -> Vec<Vec<String>> {
        server_reqs
            .iter()
            .filter(|r| r.url.path() == p)
            .map(|r| {
                let mut v: Vec<String> = r
                    .headers
                    .get("cookie")
                    .and_then(|h| h.to_str().ok())
                    .map(|s| s.split("; ").map(str::to_string).collect())
                    .unwrap_or_default();
                v.sort();
                v
            })
            .collect()
    }

    #[tokio::test]
    async fn cookies_replay_to_the_same_requests() {
        let server = MockServer::start().await;
        let tpl = |c: &str| ResponseTemplate::new(200).append_header("set-cookie", c);
        Mock::given(method("GET"))
            .and(path("/a"))
            .respond_with(tpl("pa=1; Path=/a"))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/r"))
            .respond_with(
                ResponseTemplate::new(302)
                    .append_header("set-cookie", "pr=1; Path=/")
                    .append_header("location", "/a"),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/setx"))
            .respond_with(tpl("x=1; Path=/"))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/del"))
            .respond_with(tpl("x=; Path=/; Max-Age=0"))
            .mount(&server)
            .await;
        Mock::given(any())
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let base = server.uri();
        let (orig, jar) = VuClient::recording(CookieJarMode::Auto, Duration::from_secs(5), None)
            .expect("recording client");
        let jar = jar.unwrap();
        for p in ["/a", "/r", "/setx", "/del"] {
            get(&orig, &base, p).await;
        }
        // take가 원래 클라이언트의 통을 비우므로 비교 요청은 그 전에 보낸다.
        for p in ["/a", "/b", "/a/sub"] {
            get(&orig, &base, p).await;
        }
        let recorded = jar.take();
        let replay = VuClient::with_cookies(
            CookieJarMode::Auto,
            Duration::from_secs(5),
            false,
            None,
            &recorded,
        )
        .unwrap();
        for p in ["/a", "/b", "/a/sub"] {
            get(&replay, &base, p).await;
        }
        let reqs = server.received_requests().await.unwrap();
        for p in ["/a", "/b", "/a/sub"] {
            let sets = cookie_sets(&reqs, p);
            let last_orig = sets.iter().rev().nth(1).unwrap();
            let last_replay = sets.last().unwrap();
            assert_eq!(last_orig, last_replay, "{p}");
        }
        let a = cookie_sets(&reqs, "/a");
        assert!(a.last().unwrap().contains(&"pa=1".to_string()));
        assert!(a.last().unwrap().contains(&"pr=1".to_string()));
        assert!(!a.last().unwrap().contains(&"x=1".to_string()));
    }
}
