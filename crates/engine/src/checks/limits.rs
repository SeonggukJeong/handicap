//! 본문 검사 상한 (ADR-0071: 상한은 넓히기만 한다 — 저장된 옛 run 시나리오를 다시 읽을 때도 이
//! 검사를 거치므로 좁히면 옛 리포트가 스텝 이름·준비 구간·인사이트를 조용히 잃는다).
//! 같은 숫자를 `testdata/body_check_limits.json`에 두고 Rust·UI 테스트가 함께 읽는다.

/// 스텝마다 본문 검사 줄 수.
pub const MAX_BODY_CHECKS_PER_STEP: usize = 32;
/// JSON 경로 글자 수(코드포인트). 1 이상.
pub const MAX_CHECK_PATH_CHARS: usize = 500;
/// 글자 값·목록 원소 하나의 글자 수(코드포인트).
pub const MAX_CHECK_VALUE_CHARS: usize = 1000;
/// `one_of`·`not_one_of` 목록 원소 수. 1 이상.
pub const MAX_ONE_OF_ITEMS: usize = 64;
/// 정규식 글자 수(코드포인트).
pub const MAX_REGEX_CHARS: usize = 1000;
/// 시나리오 전체(준비 스텝·loop·if·parallel 안 포함)의 정규식 줄(`matches`·`not_matches`) 수.
/// 정규식은 읽을 때 모두 컴파일해 쥐므로(줄마다 컴파일 크기 상한까지) 시나리오 하나가 쓰는
/// 메모리·CPU를 이 수로 묶는다.
pub const MAX_REGEX_LINES_PER_SCENARIO: usize = 64;
/// 정규식 컴파일 크기 상한(`regex::RegexBuilder::size_limit`).
pub const REGEX_SIZE_LIMIT: usize = 1 << 20;
/// trace 오류 글에 싣는 받은 값의 글자 수(코드포인트).
pub const MAX_SHOWN_ACTUAL_CHARS: usize = 200;

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fixture {
        max_per_step: usize,
        path_max: usize,
        value_max: usize,
        one_of_max: usize,
        regex_max: usize,
        regex_size_limit: usize,
        shown_actual_max: usize,
        regex_lines_max: usize,
    }

    #[test]
    fn limits_match_shared_fixture() {
        let f: Fixture = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/body_check_limits.json"
        )))
        .expect("body_check_limits.json");
        assert_eq!(f.max_per_step, MAX_BODY_CHECKS_PER_STEP);
        assert_eq!(f.path_max, MAX_CHECK_PATH_CHARS);
        assert_eq!(f.value_max, MAX_CHECK_VALUE_CHARS);
        assert_eq!(f.one_of_max, MAX_ONE_OF_ITEMS);
        assert_eq!(f.regex_max, MAX_REGEX_CHARS);
        assert_eq!(f.regex_size_limit, REGEX_SIZE_LIMIT);
        assert_eq!(f.shown_actual_max, MAX_SHOWN_ACTUAL_CHARS);
        assert_eq!(f.regex_lines_max, MAX_REGEX_LINES_PER_SCENARIO);
    }
}
