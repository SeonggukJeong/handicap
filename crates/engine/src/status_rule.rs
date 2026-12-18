//! 상태 코드 판정 규칙. 검사(`assert`) 줄이 없으면 400 이상이 오류(기본 규칙),
//! 있으면 그 줄들만 따른다(모든 줄 만족). `any` 줄은 늘 만족.

use crate::scenario::{Assertion, StatusExpect};

/// 판정 결과. `Mismatch` = 검사 줄 불일치, `DefaultRule` = 검사 없는 스텝의 400 이상.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusVerdict {
    Pass,
    Mismatch,
    DefaultRule,
}

fn satisfies(expect: &StatusExpect, status: u16) -> bool {
    match expect {
        StatusExpect::One(c) => *c == status,
        StatusExpect::AnyOf(cs) => cs.contains(&status),
        StatusExpect::Any => true,
    }
}

/// 본문 검사 줄이 하나라도 있는가.
pub fn has_body_checks(asserts: &[Assertion]) -> bool {
    asserts.iter().any(|a| matches!(a, Assertion::Body(_)))
}

/// 상태 코드 줄만 걸러 낸다(할당 없음). 본문 검사 줄은 상태 코드 규칙과 무관.
fn status_lines(asserts: &[Assertion]) -> impl Iterator<Item = &StatusExpect> {
    asserts.iter().filter_map(|a| match a {
        Assertion::Status(e) => Some(e),
        Assertion::Body(_) => None,
    })
}

/// 응답 상태 코드 판정. 할당 없음. 상태 줄이 없으면(본문 줄만 있어도) 기본 규칙.
pub fn judge_status(asserts: &[Assertion], status: u16) -> StatusVerdict {
    let mut lines = status_lines(asserts).peekable();
    if lines.peek().is_none() {
        return if status >= 400 {
            StatusVerdict::DefaultRule
        } else {
            StatusVerdict::Pass
        };
    }
    if lines.all(|e| satisfies(e, status)) {
        StatusVerdict::Pass
    } else {
        StatusVerdict::Mismatch
    }
}

/// 상태 줄이 모두 `any`뿐(1개 이상)이라 상태 코드를 확인하지 않는 스텝인가.
pub fn status_unchecked(asserts: &[Assertion]) -> bool {
    let mut lines = status_lines(asserts).peekable();
    lines.peek().is_some() && lines.all(|e| matches!(e, StatusExpect::Any))
}

/// 판정에 대응하는 오류 글. `Pass`면 `None`. 불일치 글은 처음 어긋난 상태 줄의 기대값.
pub fn status_error_text(asserts: &[Assertion], status: u16, v: StatusVerdict) -> Option<String> {
    match v {
        StatusVerdict::Pass => None,
        StatusVerdict::DefaultRule => Some(format!("status {status} (>= 400)")),
        StatusVerdict::Mismatch => status_lines(asserts).find_map(|e| match e {
            StatusExpect::One(c) if *c != status => Some(format!("status {status} != {c}")),
            StatusExpect::AnyOf(cs) if !cs.contains(&status) => {
                let list = cs.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
                Some(format!("status {status} not in [{list}]"))
            }
            StatusExpect::One(_) | StatusExpect::AnyOf(_) | StatusExpect::Any => None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::StatusVerdict::*;
    use super::*;

    fn one(c: u16) -> Assertion {
        Assertion::Status(StatusExpect::One(c))
    }
    fn list(cs: &[u16]) -> Assertion {
        Assertion::Status(StatusExpect::AnyOf(cs.to_vec()))
    }
    fn any() -> Assertion {
        Assertion::Status(StatusExpect::Any)
    }

    fn read(y: &str) -> Result<Assertion, serde_yaml::Error> {
        serde_yaml::from_str::<Assertion>(y)
    }

    #[test]
    fn status_one_reads_and_writes_number() {
        let a = read("status: 200").unwrap();
        assert_eq!(a, one(200));
        assert_eq!(serde_yaml::to_string(&a).unwrap().trim(), "status: 200");
    }

    #[test]
    fn status_list_reads() {
        assert_eq!(read("status: [200, 409]").unwrap(), list(&[200, 409]));
        let a = list(&[200, 409]);
        let out = serde_yaml::to_string(&a).unwrap();
        assert_eq!(read(&out).unwrap(), a);
    }

    #[test]
    fn status_single_list_reads_as_one() {
        let a = read("status: [200]").unwrap();
        assert_eq!(a, one(200));
        assert_eq!(serde_yaml::to_string(&a).unwrap().trim(), "status: 200");
        // 코드에서 직접 만든 원소 하나짜리 목록도 숫자로 쓴다.
        assert_eq!(
            serde_yaml::to_string(&list(&[200])).unwrap().trim(),
            "status: 200"
        );
    }

    #[test]
    fn status_rejects_bad_numbers() {
        for y in [
            "status: -1",
            "status: 70000",
            "status: 200.5",
            "status: [200, -1]",
        ] {
            assert!(read(y).is_err(), "{y} must be rejected");
        }
    }

    #[test]
    fn status_duplicate_list_accepted() {
        assert_eq!(read("status: [200, 200]").unwrap(), list(&[200, 200]));
    }

    #[test]
    fn status_any_reads_and_writes() {
        let a = read("status: any").unwrap();
        assert_eq!(a, any());
        assert_eq!(serde_yaml::to_string(&a).unwrap().trim(), "status: any");
    }

    #[test]
    fn status_empty_list_is_error() {
        assert!(read("status: []").is_err());
    }

    #[test]
    fn status_unknown_word_is_error() {
        let e = read("status: all").unwrap_err().to_string();
        assert!(e.contains("any"), "message: {e}");
    }

    #[test]
    fn judge_table() {
        assert_eq!(judge_status(&[], 200), Pass);
        assert_eq!(judge_status(&[], 302), Pass);
        assert_eq!(judge_status(&[], 399), Pass);
        assert_eq!(judge_status(&[], 400), DefaultRule);
        assert_eq!(judge_status(&[], 404), DefaultRule);
        assert_eq!(judge_status(&[], 500), DefaultRule);
        assert_eq!(judge_status(&[one(404)], 404), Pass);
        assert_eq!(judge_status(&[one(404)], 200), Mismatch);
        assert_eq!(judge_status(&[list(&[200, 409])], 409), Pass);
        assert_eq!(judge_status(&[list(&[200, 409])], 500), Mismatch);
        assert_eq!(judge_status(&[any()], 500), Pass);
        assert_eq!(judge_status(&[one(200), one(201)], 200), Mismatch);
        assert_eq!(judge_status(&[any(), one(200)], 200), Pass);
        assert_eq!(judge_status(&[any(), one(200)], 500), Mismatch);
    }

    #[test]
    fn unchecked_table() {
        assert!(!status_unchecked(&[]));
        assert!(!status_unchecked(&[one(200)]));
        assert!(status_unchecked(&[any()]));
        assert!(status_unchecked(&[any(), any()]));
        assert!(!status_unchecked(&[any(), one(200)]));
    }

    #[test]
    fn error_text_contract() {
        assert_eq!(
            status_error_text(&[], 404, DefaultRule).as_deref(),
            Some("status 404 (>= 400)")
        );
        assert_eq!(
            status_error_text(&[one(200)], 503, Mismatch).as_deref(),
            Some("status 503 != 200")
        );
        assert_eq!(
            status_error_text(&[list(&[200, 409])], 503, Mismatch).as_deref(),
            Some("status 503 not in [200, 409]")
        );
        assert_eq!(status_error_text(&[], 200, Pass), None);
        // 처음 어긋난 줄의 기대값
        assert_eq!(
            status_error_text(&[one(200), one(201)], 200, Mismatch).as_deref(),
            Some("status 200 != 201")
        );
        // 지킨 목록 줄은 건너뛰고 그 뒤의 어긋난 줄을 적는다
        assert_eq!(
            status_error_text(&[list(&[200, 409]), one(201)], 200, Mismatch).as_deref(),
            Some("status 200 != 201")
        );
    }

    fn body() -> Assertion {
        read(r#"body: {op: not_contains, value: "x"}"#).unwrap()
    }

    #[test]
    fn body_only_step_uses_default_rule() {
        assert_eq!(judge_status(&[body()], 500), DefaultRule);
        assert_eq!(judge_status(&[body()], 200), Pass);
        assert_eq!(
            status_error_text(&[body()], 500, DefaultRule).as_deref(),
            Some("status 500 (>= 400)")
        );
    }

    #[test]
    fn body_lines_do_not_affect_unchecked() {
        assert!(status_unchecked(&[any(), body()]));
        assert!(!status_unchecked(&[body()]));
        assert!(!status_unchecked(&[one(200), body()]));
    }

    #[test]
    fn codes_plus_body() {
        assert_eq!(judge_status(&[one(200), body()], 200), Pass);
        assert_eq!(judge_status(&[body(), one(200)], 500), Mismatch);
        assert_eq!(
            status_error_text(&[body(), one(200)], 500, Mismatch).as_deref(),
            Some("status 500 != 200")
        );
    }

    #[test]
    fn has_body_checks_table() {
        assert!(!has_body_checks(&[]));
        assert!(!has_body_checks(&[one(200)]));
        assert!(has_body_checks(&[one(200), body()]));
    }
}
