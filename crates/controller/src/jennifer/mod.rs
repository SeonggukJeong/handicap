pub mod client;
pub mod collector;
pub mod config;
pub mod pods;
pub mod read;

/// `run_jennifer.note`에 쓰는 고정 문구(spec R17·R20·R21·R22·R27).
pub const NOTE_NO_CONNECTION: &str = "Jennifer 연결이 등록되어 있지 않아 수집하지 않았습니다";
pub const NOTE_NEVER_POLLED: &str = "run이 수집을 시작하기 전에 끝나 모은 값이 없습니다";
pub const NOTE_NO_DOMAIN_LIST: &str = "Jennifer 도메인 목록을 받지 못해 수집하지 못했습니다";
pub const NOTE_LIFETIME_CAP: &str = "수집 시간이 상한을 넘어 멈췄습니다";
pub const NOTE_CONNECTION_CHANGED: &str = "수집 도중 Jennifer 연결이 바뀌어 멈췄습니다";
pub const NOTE_STATUS_READ_FAILED: &str = "run 상태를 읽지 못해 수집을 멈췄습니다";
pub const NOTE_DOMAINS_CAPPED: &str = "도메인이 64개를 넘어 앞의 64개만 모았습니다";
