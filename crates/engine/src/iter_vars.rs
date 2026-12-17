//! 반복 하나의 flow 변수 표 — 「자기 값 + 함께 읽는 준비 값」(setup-share D14).
//!
//! 준비 값은 크고 많은 슬롯이 나눠 쓸 수 있다. 반복과 병렬 분기는 그 표의 포인터만 들고,
//! 자기가 쓴 값(시나리오 변수·데이터셋·추출)만 따로 가진다.

use std::collections::BTreeMap;
use std::sync::Arc;

/// 템플릿이 변수 하나를 읽는 길.
pub trait VarLookup: std::fmt::Debug + Sync {
    fn lookup(&self, name: &str) -> Option<&str>;
}

/// 읽고 쓰는 변수 표.
pub trait VarStore: VarLookup {
    fn put(&mut self, name: String, value: String);
}

impl VarLookup for BTreeMap<String, String> {
    fn lookup(&self, name: &str) -> Option<&str> {
        self.get(name).map(String::as_str)
    }
}

impl VarStore for BTreeMap<String, String> {
    fn put(&mut self, name: String, value: String) {
        self.insert(name, value);
    }
}

/// 읽기는 `own` 먼저, 없으면 `shared`. 우선순위: 시나리오 변수 < 준비 값 < 데이터셋 < 추출.
#[derive(Clone, Default)]
pub(crate) struct IterVars {
    own: BTreeMap<String, String>,
    shared: Option<Arc<BTreeMap<String, String>>>,
}

impl IterVars {
    /// `base`를 지금까지의 값 위에 덮는다: 같은 이름은 `own`에서 지우고 포인터만 단다.
    /// 이 뒤에 `put`한 값은 `base`를 이긴다. 표 하나에 한 번만 부른다.
    pub(crate) fn share(&mut self, base: &Arc<BTreeMap<String, String>>) {
        debug_assert!(self.shared.is_none(), "share: already has a shared base");
        if base.is_empty() {
            return;
        }
        for name in base.keys() {
            self.own.remove(name);
        }
        self.shared = Some(base.clone());
    }

    /// 값을 모두 복사한 한 표. 준비 구간(`run_section`)에 넘길 사본을 만들 때만 쓴다.
    pub(crate) fn to_map(&self) -> BTreeMap<String, String> {
        let Some(shared) = &self.shared else {
            return self.own.clone();
        };
        let mut all = shared.as_ref().clone();
        all.extend(self.own.iter().map(|(k, v)| (k.clone(), v.clone())));
        all
    }
}

impl From<BTreeMap<String, String>> for IterVars {
    fn from(own: BTreeMap<String, String>) -> Self {
        Self { own, shared: None }
    }
}

impl VarLookup for IterVars {
    fn lookup(&self, name: &str) -> Option<&str> {
        match self.own.get(name) {
            Some(v) => Some(v),
            None => self.shared.as_ref()?.get(name).map(String::as_str),
        }
    }
}

impl VarStore for IterVars {
    fn put(&mut self, name: String, value: String) {
        self.own.insert(name, value);
    }
}

/// 이름만 — 값에는 토큰이 들 수 있다.
impl std::fmt::Debug for IterVars {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let shared: Vec<&String> = self.shared.iter().flat_map(|s| s.keys()).collect();
        f.debug_struct("IterVars")
            .field("own", &self.own.keys().collect::<Vec<_>>())
            .field("shared", &shared)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn shared_is_read_after_own() {
        let mut v = IterVars::from(m(&[("a", "own")]));
        v.share(&Arc::new(m(&[("t", "base")])));
        assert_eq!(v.lookup("a"), Some("own"));
        assert_eq!(v.lookup("t"), Some("base"));
        assert_eq!(v.lookup("nope"), None);
    }

    #[test]
    fn share_drops_lower_priority_names() {
        let mut v = IterVars::from(m(&[("user", "a")]));
        v.share(&Arc::new(m(&[("user", "b")])));
        assert_eq!(v.lookup("user"), Some("b"));
    }

    #[test]
    fn put_after_share_wins() {
        let base = Arc::new(m(&[("user", "b")]));
        let mut v = IterVars::default();
        v.share(&base);
        v.put("user".into(), "row".into());
        assert_eq!(v.lookup("user"), Some("row"));
        assert_eq!(base["user"], "b", "함께 읽는 표는 바뀌지 않는다");
    }

    #[test]
    fn clone_shares_base() {
        let base = Arc::new(m(&[("t", "1")]));
        let mut v = IterVars::default();
        v.share(&base);
        let clones: Vec<IterVars> = (0..100).map(|_| v.clone()).collect();
        assert_eq!(Arc::strong_count(&base), 102);
        assert!(clones.iter().all(|c| c.lookup("t") == Some("1")));
        drop(clones);
        drop(v);
        assert_eq!(Arc::strong_count(&base), 1);
    }

    #[test]
    fn empty_base_is_not_held() {
        let base = Arc::new(BTreeMap::new());
        let mut v = IterVars::from(m(&[("a", "1")]));
        v.share(&base);
        assert_eq!(Arc::strong_count(&base), 1);
        assert_eq!(v.lookup("a"), Some("1"));
    }

    #[test]
    fn to_map_matches_old_overlay() {
        let seed = m(&[("a", "seed"), ("user", "seed"), ("row", "seed")]);
        let setup = m(&[("user", "setup"), ("token", "setup"), ("both", "setup")]);
        let row = m(&[("row", "row"), ("both", "row")]);

        let mut old = seed.clone();
        old.extend(setup.clone());
        old.extend(row.clone());

        let mut v = IterVars::from(seed.clone());
        assert_eq!(v.to_map(), seed, "함께 읽는 표가 없을 때");
        v.share(&Arc::new(setup));
        for (k, val) in row {
            v.put(k, val);
        }
        assert_eq!(v.to_map(), old);
        for (k, val) in &old {
            assert_eq!(v.lookup(k), Some(val.as_str()), "{k}");
        }
    }

    #[test]
    fn debug_shows_names_only() {
        let mut v = IterVars::from(m(&[("user", "SECRET-own")]));
        v.share(&Arc::new(m(&[("token", "SECRET-base")])));
        assert_eq!(
            format!("{v:?}"),
            r#"IterVars { own: ["user"], shared: ["token"] }"#
        );
    }
}
