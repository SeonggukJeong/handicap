use handicap_controller::worker_health as wh;

#[test]
fn constants_match_spec_4_1() {
    assert_eq!(wh::CPU_SATURATED_PERMILLE, 900);
    assert_eq!(wh::STALL_US, 50_000);
    assert_eq!(wh::SWAP_GROWTH_BYTES, 64 * 1024 * 1024);
    assert_eq!(wh::SWAP_WINDOW_S, 10);
    assert_eq!(wh::MERGE_GAP_S, 4);
    assert_eq!(wh::LIVE_WINDOW_S, 5);
    assert_eq!(wh::LIVE_SILENT_MS, 5_000);
}
