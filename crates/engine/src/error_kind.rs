//! Transport send-실패 분류 (spec 2026-08-01-error-taxonomy §3.1, 2026-12-05-error-kind-detail A1–A3).
//!
//! 규칙 3·4·5·7은 best-effort 문자열 매치 — 미스매치는 `Other` 안전 폴백(오분류보다 미분류).
//! 체인 각 링크의 개별 `to_string()`만 사용한다. 최상위 `reqwest::Error`의
//! `Display`/`Debug`는 URL(크레덴셜 포함 가능)을 렌더하므로 절대 사용 금지.

use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, PoisonError};

/// `OtherOs`가 실을 수 있는 운영체제 오류 번호 범위(양 끝 포함).
const OTHER_OS_RANGE: std::ops::RangeInclusive<i32> = 1..=99_999;

/// 번호마다 한 번 만든 와이어 글자. 번호는 `OTHER_OS_RANGE` 안이라 표 크기는 99,999개 이하.
static OTHER_OS: LazyLock<Mutex<BTreeMap<u32, &'static str>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

fn other_os_str(n: u32) -> &'static str {
    if !i32::try_from(n).is_ok_and(|n| OTHER_OS_RANGE.contains(&n)) {
        return "other";
    }
    let mut table = OTHER_OS.lock().unwrap_or_else(PoisonError::into_inner);
    table
        .entry(n)
        .or_insert_with(|| Box::leak(format!("other_os_{n}").into_boxed_str()))
}

/// 와이어 글자가 `other_os_<n>`(`n` = 1..=99,999, 앞자리 0 없음)인가.
pub fn is_other_os_wire(s: &str) -> bool {
    let Some(digits) = s.strip_prefix("other_os_") else {
        return false;
    };
    (1..=5).contains(&digits.len())
        && digits.bytes().all(|b| b.is_ascii_digit())
        && !digits.starts_with('0')
}

/// 열거형·`ALL`·`as_str`를 한 목록에서 만든다 — 변형을 더하면 세 곳이 함께 바뀐다.
macro_rules! error_kinds {
    (@unit $variant:ident) => {
        ()
    };
    ($( $(#[$meta:meta])* $variant:ident => $wire:literal, )+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum ErrorKind {
            $( $(#[$meta])* $variant, )+
            /// 이름 없는 운영체제 오류 번호(`other_os_<n>`). 값이 열려 있어 `ALL`에 없다.
            OtherOs(u32),
        }

        impl ErrorKind {
            /// 고정 종류 전부(선언 순) — `OtherOs`는 값이 열려 있어 목록에 없다.
            pub const ALL: [ErrorKind; <[()]>::len(&[$( error_kinds!(@unit $variant) ),+])] =
                [$( ErrorKind::$variant ),+];

            /// 범위(1..=99,999) 안의 번호만 `OtherOs`로 만든다.
            pub fn other_os(n: i32) -> Option<ErrorKind> {
                OTHER_OS_RANGE
                    .contains(&n)
                    .then(|| ErrorKind::OtherOs(n as u32))
            }

            pub fn as_str(&self) -> &'static str {
                match self {
                    $( ErrorKind::$variant => $wire, )+
                    ErrorKind::OtherOs(n) => other_os_str(*n),
                }
            }
        }
    };
}

error_kinds! {
    ConnectRefused => "connect_refused",
    ConnectionReset => "connection_reset",
    ConnectTimeout => "connect_timeout",
    Timeout => "timeout",
    Dns => "dns",
    Tls => "tls",
    LocalPortExhaustion => "local_port_exhaustion",
    Other => "other",
    /// 비워진 값이 든 주소라 보내지 않음. `classify_send_error`는 이 값을 만들지 않는다.
    BlankVar => "blank_var",
    ConnectionAborted => "connection_aborted",
    NetworkUnreachable => "network_unreachable",
    PermissionDenied => "permission_denied",
    TooManyOpenFiles => "too_many_open_files",
    Canceled => "canceled",
}

/// 파일 핸들(소켓 포함) 고갈을 뜻하는 운영체제 번호인가. 그 밖 플랫폼은 없음.
fn is_fd_exhaustion(code: i32) -> bool {
    #[cfg(unix)]
    {
        // EMFILE(24)·ENFILE(23)
        matches!(code, 23 | 24)
    }
    #[cfg(windows)]
    {
        // WSAEMFILE
        code == 10024
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = code;
        false
    }
}

/// 규칙 6: 체인에서 운영체제 번호(`raw_os_error`)가 범위 안인 **첫** io::Error.
fn os_code_class(top: &(dyn std::error::Error + 'static)) -> Option<ErrorKind> {
    let mut cur: Option<&(dyn std::error::Error + 'static)> = Some(top);
    while let Some(e) = cur {
        if let Some(k) = e
            .downcast_ref::<std::io::Error>()
            .and_then(|io| io.raw_os_error())
            .and_then(ErrorKind::other_os)
        {
            return Some(k);
        }
        cur = e.source();
    }
    None
}

/// 규칙 1: 선별적 io-kind 스캔 — kind가 매핑 대상이거나 운영체제 번호가 파일 핸들 고갈인
/// **첫** io::Error만 채택, 그 외(예: DNS 아래 Other, rustls의 InvalidData)는 무시하고 계속 walk.
pub(crate) fn io_kind_class(top: &(dyn std::error::Error + 'static)) -> Option<ErrorKind> {
    let mut cur: Option<&(dyn std::error::Error + 'static)> = Some(top);
    while let Some(e) = cur {
        if let Some(io) = e.downcast_ref::<std::io::Error>() {
            match io.kind() {
                std::io::ErrorKind::AddrNotAvailable => {
                    return Some(ErrorKind::LocalPortExhaustion);
                }
                std::io::ErrorKind::ConnectionRefused => return Some(ErrorKind::ConnectRefused),
                std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::BrokenPipe => {
                    return Some(ErrorKind::ConnectionReset);
                }
                std::io::ErrorKind::ConnectionAborted => {
                    return Some(ErrorKind::ConnectionAborted);
                }
                std::io::ErrorKind::HostUnreachable
                | std::io::ErrorKind::NetworkUnreachable
                | std::io::ErrorKind::NetworkDown => return Some(ErrorKind::NetworkUnreachable),
                std::io::ErrorKind::PermissionDenied => return Some(ErrorKind::PermissionDenied),
                _ => {
                    if io.raw_os_error().is_some_and(is_fd_exhaustion) {
                        return Some(ErrorKind::TooManyOpenFiles);
                    }
                }
            }
        }
        cur = e.source();
    }
    None
}

/// 체인 각 링크의 개별 Display. `top` 자신도 포함하되, 호출부(`classify_send_error`)는
/// `e.source()`부터 넘겨 최상위 reqwest Display가 절대 섞이지 않게 한다.
pub(crate) fn chain_messages(top: &(dyn std::error::Error + 'static)) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<&(dyn std::error::Error + 'static)> = Some(top);
    while let Some(e) = cur {
        out.push(e.to_string());
        cur = e.source();
    }
    out
}

pub fn classify_send_error(e: &reqwest::Error) -> ErrorKind {
    use std::error::Error;
    // 체인은 e.source()부터: 최상위 reqwest Display/Debug 비접촉.
    classify_chain(e.source(), e.is_timeout(), e.is_connect())
}

/// 규칙 1–8 본체. `src`는 최상위 reqwest 오류의 `source()`.
fn classify_chain(
    src: Option<&(dyn std::error::Error + 'static)>,
    is_timeout: bool,
    is_connect: bool,
) -> ErrorKind {
    // 규칙 1 — io 종류·파일 핸들 번호 스캔.
    if let Some(src) = src {
        if let Some(k) = io_kind_class(src) {
            return k;
        }
    }
    // 규칙 2 — 타임아웃 플래그.
    if is_timeout {
        return if is_connect {
            ErrorKind::ConnectTimeout
        } else {
            ErrorKind::Timeout
        };
    }
    let msgs = match src {
        Some(src) => chain_messages(src),
        None => Vec::new(), // 비재시도 Canceled 등 source 없는 형태 → Other (리뷰 N5)
    };
    // 규칙 3 — DNS (hyper-util ConnectError Display 형식).
    if is_connect && msgs.iter().any(|m| m.contains("dns error")) {
        return ErrorKind::Dns;
    }
    // 규칙 4 — keep-alive 조기 종료 (hyper Kind::IncompleteMessage의 Display).
    if msgs
        .iter()
        .any(|m| m.contains("connection closed before message completed"))
    {
        return ErrorKind::ConnectionReset;
    }
    // 규칙 5 — TLS (best-effort; rustls 다운캐스트 금지 — 직접 의존 없음, 리뷰 R3).
    if msgs.iter().any(|m| {
        let l = m.to_lowercase();
        l.contains("tls") || l.contains("certificate") || l.contains("handshake")
    }) {
        return ErrorKind::Tls;
    }
    // 규칙 6 — 이름 없는 운영체제 오류 번호.
    if let Some(k) = src.and_then(os_code_class) {
        return k;
    }
    // 규칙 7 — 요청 취소(연결이 준비되기 전에 닫힘).
    if msgs
        .iter()
        .any(|m| m.contains("operation was canceled") || m.contains("client error (Canceled)"))
    {
        return ErrorKind::Canceled;
    }
    // 규칙 8
    ErrorKind::Other
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt;

    /// 합성 체인 노드: 임의 메시지 + 임의 source. 필드는 `Send + Sync` 바운드까지
    /// 갖는다 — `io::Error::new`(아래 `io_node`/falls-through 테스트)의
    /// `E: Into<Box<dyn Error + Send + Sync>>` 요구를 만족시켜야 `Node`를 그
    /// 인자로 쓸 수 있다(brief 원안은 `+ 'static`만이라 이 용도에 미달).
    #[derive(Debug)]
    struct Node(
        String,
        Option<Box<dyn std::error::Error + Send + Sync + 'static>>,
    );
    impl fmt::Display for Node {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "{}", self.0)
        }
    }
    impl std::error::Error for Node {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            // `Option<&T>` coercion (dropping Send+Sync) doesn't happen implicitly
            // through `as_deref()`'s return position — coerce explicitly per-ref.
            self.1
                .as_deref()
                .map(|e| e as &(dyn std::error::Error + 'static))
        }
    }
    // `std::io::Error::new` requires `Send + Sync` on the inner cause (brief 원안의
    // `Box<dyn Error + 'static>`는 이 바운드를 만족 못 해 컴파일 실패 — Send+Sync로
    // 교정. 반환 참조는 여전히 `&(dyn Error + 'static)`로 auto-trait만 드롭돼 호출부
    // 시그니처는 brief 그대로.
    fn io_node(
        kind: std::io::ErrorKind,
        inner: Option<Box<dyn std::error::Error + Send + Sync + 'static>>,
    ) -> Box<dyn std::error::Error + Send + Sync + 'static> {
        match inner {
            Some(i) => Box::new(std::io::Error::new(kind, i)),
            None => Box::new(std::io::Error::new(kind, "x")),
        }
    }

    #[test]
    fn io_kind_maps_the_three_families() {
        assert_eq!(
            io_kind_class(&*io_node(std::io::ErrorKind::AddrNotAvailable, None)),
            Some(ErrorKind::LocalPortExhaustion)
        );
        assert_eq!(
            io_kind_class(&*io_node(std::io::ErrorKind::ConnectionRefused, None)),
            Some(ErrorKind::ConnectRefused)
        );
        assert_eq!(
            io_kind_class(&*io_node(std::io::ErrorKind::ConnectionReset, None)),
            Some(ErrorKind::ConnectionReset)
        );
        assert_eq!(
            io_kind_class(&*io_node(std::io::ErrorKind::BrokenPipe, None)),
            Some(ErrorKind::ConnectionReset)
        );
    }

    #[test]
    fn io_kind_falls_through_unmapped_kinds() {
        // 함정(brief 원안 대비 수정): std `io::Error::source()`는
        // `Custom(c) => c.error.source()`로 위임한다(자기 자신의 cause를 그대로
        // 반환하지 않음 — rustlib std/io/error.rs 확인) — 그래서
        // `io::Error::new(Other, inner_io_error)`로 직접 중첩하면
        // `outer.source()`가 `inner_io_error`가 아니라 그 *grandchild*
        // (`inner_io_error.source()` = None)로 건너뛰어 버려 이 테스트의 의도
        // (비매핑 kind를 지나쳐 다음 링크에서 매치)를 검증할 수 없다. `Node`를
        // 중간 링크로 넣어 `outer.source() == Some(inner)`가 되도록 한다.
        let inner: Box<dyn std::error::Error + Send + Sync + 'static> = Box::new(
            std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "x"),
        );
        let link = Node("dns error".into(), Some(inner));
        let outer = std::io::Error::other(link);
        assert_eq!(io_kind_class(&outer), Some(ErrorKind::ConnectRefused));
        let lone = io_node(std::io::ErrorKind::Other, None);
        assert_eq!(io_kind_class(&*lone), None);
    }

    #[test]
    fn chain_messages_collects_each_link_only() {
        let chain = Node(
            "outer msg".into(),
            Some(Box::new(Node("inner msg".into(), None))),
        );
        assert_eq!(
            chain_messages(&chain),
            vec!["outer msg".to_string(), "inner msg".to_string()]
        );
    }

    #[test]
    fn all_and_wire_strings_are_pinned() {
        // 와이어 계약 스냅샷 — `ALL`의 순서와 각 변형의 글자 (변경 = 계약 위반).
        let pairs: Vec<(ErrorKind, &str)> =
            ErrorKind::ALL.iter().map(|k| (*k, k.as_str())).collect();
        assert_eq!(
            pairs,
            vec![
                (ErrorKind::ConnectRefused, "connect_refused"),
                (ErrorKind::ConnectionReset, "connection_reset"),
                (ErrorKind::ConnectTimeout, "connect_timeout"),
                (ErrorKind::Timeout, "timeout"),
                (ErrorKind::Dns, "dns"),
                (ErrorKind::Tls, "tls"),
                (ErrorKind::LocalPortExhaustion, "local_port_exhaustion"),
                (ErrorKind::Other, "other"),
                (ErrorKind::BlankVar, "blank_var"),
                (ErrorKind::ConnectionAborted, "connection_aborted"),
                (ErrorKind::NetworkUnreachable, "network_unreachable"),
                (ErrorKind::PermissionDenied, "permission_denied"),
                (ErrorKind::TooManyOpenFiles, "too_many_open_files"),
                (ErrorKind::Canceled, "canceled"),
            ]
        );
    }

    use std::io::{Error as IoError, ErrorKind as IoKind};

    /// 규칙 1에 걸리지 않는 운영체제 번호(ENOBUFS / WSAENOBUFS).
    #[cfg(target_os = "linux")]
    const UNMAPPED_OS: i32 = 105;
    #[cfg(all(unix, not(target_os = "linux")))]
    const UNMAPPED_OS: i32 = 55;
    #[cfg(windows)]
    const UNMAPPED_OS: i32 = 10055;

    fn dyn_err(e: &Node) -> &(dyn std::error::Error + 'static) {
        e
    }

    fn msg_chain(msgs: &[&str]) -> Node {
        let (first, rest) = msgs.split_first().unwrap();
        let inner = if rest.is_empty() {
            None
        } else {
            let b: Box<dyn std::error::Error + Send + Sync + 'static> = Box::new(msg_chain(rest));
            Some(b)
        };
        Node((*first).to_string(), inner)
    }

    fn os_node() -> Node {
        Node(
            "boom".into(),
            Some(Box::new(IoError::from_raw_os_error(UNMAPPED_OS))),
        )
    }

    #[test]
    fn io_kind_maps_new_named_kinds() {
        let cases = [
            (IoKind::ConnectionAborted, ErrorKind::ConnectionAborted),
            (IoKind::HostUnreachable, ErrorKind::NetworkUnreachable),
            (IoKind::NetworkUnreachable, ErrorKind::NetworkUnreachable),
            (IoKind::NetworkDown, ErrorKind::NetworkUnreachable),
            (IoKind::PermissionDenied, ErrorKind::PermissionDenied),
        ];
        for (k, want) in cases {
            assert_eq!(io_kind_class(&*io_node(k, None)), Some(want), "{k:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn fd_exhaustion_codes_map() {
        for code in [24, 23] {
            assert_eq!(
                io_kind_class(&IoError::from_raw_os_error(code)),
                Some(ErrorKind::TooManyOpenFiles),
                "{code}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn fd_exhaustion_codes_map() {
        assert_eq!(
            io_kind_class(&IoError::from_raw_os_error(10024)),
            Some(ErrorKind::TooManyOpenFiles)
        );
    }

    #[test]
    fn first_mapped_io_wins() {
        let a = IoError::new(
            IoKind::ConnectionAborted,
            Node(
                "x".into(),
                Some(Box::new(IoError::from(IoKind::ConnectionReset))),
            ),
        );
        assert_eq!(io_kind_class(&a), Some(ErrorKind::ConnectionAborted));
        let b = IoError::new(
            IoKind::ConnectionReset,
            Node(
                "x".into(),
                Some(Box::new(IoError::from(IoKind::ConnectionAborted))),
            ),
        );
        assert_eq!(io_kind_class(&b), Some(ErrorKind::ConnectionReset));
    }

    #[test]
    fn os_code_rule() {
        let n = os_node();
        assert_eq!(
            classify_chain(Some(dyn_err(&n)), false, false),
            ErrorKind::OtherOs(UNMAPPED_OS as u32)
        );
    }

    #[test]
    fn os_code_bounds() {
        assert_eq!(ErrorKind::other_os(0), None);
        assert_eq!(ErrorKind::other_os(1), Some(ErrorKind::OtherOs(1)));
        assert_eq!(
            ErrorKind::other_os(99_999),
            Some(ErrorKind::OtherOs(99_999))
        );
        assert_eq!(ErrorKind::other_os(100_000), None);
        assert_eq!(ErrorKind::other_os(-1), None);
    }

    #[test]
    fn wrapped_os_error_is_other() {
        let e = IoError::other(IoError::from_raw_os_error(UNMAPPED_OS));
        assert_eq!(classify_chain(Some(&e), false, false), ErrorKind::Other);
    }

    #[cfg(unix)]
    #[test]
    fn dns_shaped_fd_exhaustion() {
        let n = Node(
            "dns error".into(),
            Some(Box::new(IoError::from_raw_os_error(24))),
        );
        assert_eq!(
            classify_chain(Some(dyn_err(&n)), false, true),
            ErrorKind::TooManyOpenFiles
        );
    }

    /// 연결 단계가 아닌 오류는 글에 "dns error"가 있어도 DNS로 세지 않는다.
    #[test]
    fn dns_text_without_connect_is_not_dns() {
        let c = msg_chain(&["dns error"]);
        assert_eq!(
            classify_chain(Some(dyn_err(&c)), false, false),
            ErrorKind::Other
        );
        assert_eq!(
            classify_chain(Some(dyn_err(&c)), false, true),
            ErrorKind::Dns
        );
    }

    /// TLS 낱말 셋은 하나만 있어도 TLS다.
    #[test]
    fn each_tls_word_alone_is_tls() {
        for m in [
            "TLS alert",
            "certificate verify failed",
            "handshake failure",
        ] {
            let c = msg_chain(&[m]);
            assert_eq!(
                classify_chain(Some(dyn_err(&c)), false, false),
                ErrorKind::Tls,
                "{m}"
            );
        }
    }

    #[test]
    fn order_tls_eof_stays_tls() {
        let e = IoError::new(IoKind::UnexpectedEof, "tls handshake eof");
        assert_eq!(classify_chain(Some(&e), false, false), ErrorKind::Tls);
    }

    #[test]
    fn order_os_code_with_tls_text_stays_tls() {
        let n = Node(
            "tls handshake failed".into(),
            Some(Box::new(IoError::from_raw_os_error(UNMAPPED_OS))),
        );
        assert_eq!(
            classify_chain(Some(dyn_err(&n)), false, false),
            ErrorKind::Tls
        );
    }

    #[test]
    fn order_timeout_before_os_code() {
        let n = os_node();
        assert_eq!(
            classify_chain(Some(dyn_err(&n)), true, false),
            ErrorKind::Timeout
        );
        assert_eq!(
            classify_chain(Some(dyn_err(&n)), true, true),
            ErrorKind::ConnectTimeout
        );
    }

    #[test]
    fn canceled_measured_shapes() {
        let c = msg_chain(&[
            "client error (Canceled)",
            "operation was canceled",
            "connection was not ready",
        ]);
        assert_eq!(
            classify_chain(Some(dyn_err(&c)), false, false),
            ErrorKind::Canceled
        );
        let c = msg_chain(&[
            "client error (Canceled)",
            "operation was canceled",
            "connection was not ready",
            "connection closed before message completed",
        ]);
        assert_eq!(
            classify_chain(Some(dyn_err(&c)), false, false),
            ErrorKind::ConnectionReset
        );
        let c = msg_chain(&["client error (Canceled)"]);
        assert_eq!(
            classify_chain(Some(dyn_err(&c)), false, false),
            ErrorKind::Canceled
        );
        let c = msg_chain(&["client error (Canceled)", "tls handshake"]);
        assert_eq!(
            classify_chain(Some(dyn_err(&c)), false, false),
            ErrorKind::Tls
        );
    }

    #[test]
    fn as_str_interns_once() {
        let a = ErrorKind::OtherOs(10055).as_str();
        let b = ErrorKind::OtherOs(10055).as_str();
        assert_eq!(a, "other_os_10055");
        assert!(std::ptr::eq(a, b));
    }

    #[test]
    fn as_str_clamps_out_of_range() {
        assert_eq!(ErrorKind::OtherOs(0).as_str(), "other");
        assert_eq!(ErrorKind::OtherOs(100_000).as_str(), "other");
    }

    #[test]
    fn is_other_os_wire_bounds() {
        for ok in ["other_os_1", "other_os_99999", "other_os_10055"] {
            assert!(is_other_os_wire(ok), "{ok}");
        }
        for bad in [
            "other_os_",
            "other_os_0",
            "other_os_012",
            "other_os_100000",
            "other_os_1x",
            "other",
            "other_os_-1",
            "other_os_+1",
            "other_os_ 1",
            "OTHER_OS_1",
        ] {
            assert!(!is_other_os_wire(bad), "{bad}");
        }
    }
}
