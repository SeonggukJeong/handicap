const MANIFEST: &str = include_str!("../Cargo.toml");

/// 절 머리(`[이름]`) 아래 줄들을 모은다. 절이 없으면 빈 목록.
fn section_lines(name: &str) -> Vec<&'static str> {
    let header = format!("[{name}]");
    let mut inside = false;
    let mut out = Vec::new();
    for line in MANIFEST.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            inside = t == header;
            continue;
        }
        if inside {
            out.push(t);
        }
    }
    out
}

#[test]
fn deps_have_no_handicap_or_hyper() {
    for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
        for line in section_lines(section) {
            for banned in ["handicap-", "hyper", "hdrhistogram"] {
                assert!(
                    !line.starts_with(banned),
                    "[{section}]에 금지된 의존이 있다: {line}"
                );
            }
        }
    }
}

#[test]
fn section_reader_sees_dependencies() {
    assert!(
        section_lines("dependencies")
            .iter()
            .any(|l| l.starts_with("tokio"))
    );
}
