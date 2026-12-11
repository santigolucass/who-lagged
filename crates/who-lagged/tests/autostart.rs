use who_lagged::autostart::schtasks_delete_args;

// Creation is covered by review_fixes.rs (task XML).
#[test]
fn schtasks_delete_args_exact() {
    assert_eq!(schtasks_delete_args(), ["/Delete", "/TN", "Who Lagged", "/F"]);
}
