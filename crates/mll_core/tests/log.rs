use mll_core::log::LogHolder;

#[test]
fn named_channels_capture_output() {
    let mut h = LogHolder::new();
    h.channel("net").write("connect\n");
    h.channel("net").write("done\n");
    h.channel("ai").write("think\n");
    assert_eq!(h.channel("net").contents(), "connect\ndone\n");
    assert_eq!(h.channel("ai").contents(), "think\n");
    assert!(h.channel("net").is_valid());
}

#[test]
fn flush_is_noop_but_valid() {
    let mut h = LogHolder::new();
    let log = h.channel("x");
    log.write("a");
    log.flush();
    assert_eq!(log.contents(), "a");
}
