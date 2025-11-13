// this test validates shell configuration statically, avoiding macOS main-thread EventLoop constraints
#[test]
fn shell_config_no_tray_and_regular_policy_present() {
    // verify we are not compiling tray feature
    #[cfg(feature = "tray-icon")]
    panic!("tray-icon feature should be disabled");

    // verify our lib sets ActivationPolicy::Regular by scanning source (cheap static check)
    let src = std::fs::read_to_string("src/lib.rs").expect("read src/lib.rs");
    assert!(src.contains("ActivationPolicy::Regular"), "ActivationPolicy::Regular not found in lib.rs");
}


