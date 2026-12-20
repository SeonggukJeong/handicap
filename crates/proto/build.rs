fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 준비 결과의 값·쿠키를 그대로 찍는 `Debug`는 만들지 않는다. 손으로 쓴 것이 `src/lib.rs`에 있다.
    let mut config = tonic_build::Config::new();
    config.skip_debug([
        ".handicap.coordinator.v1.SetupBundle",
        ".handicap.coordinator.v1.SetCookie",
        ".handicap.coordinator.v1.FailureFieldValue",
    ]);
    tonic_build::configure()
        .build_server(true)
        .build_client(true)
        .compile_protos_with_config(config, &["proto/coordinator.proto"], &["proto"])?;
    Ok(())
}
