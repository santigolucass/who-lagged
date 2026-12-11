use std::path::Path;
use who_lagged::autostart::{schtasks_create_args, schtasks_delete_args};

#[test]
fn schtasks_args_exact() {
    assert_eq!(
        schtasks_create_args(Path::new("C:\\WhoLagged\\who-lagged.exe")),
        ["/Create", "/TN", "Who Lagged", "/TR", "\"C:\\WhoLagged\\who-lagged.exe\"", "/SC", "ONLOGON", "/RL", "HIGHEST", "/F"]
    );
    assert_eq!(schtasks_delete_args(), ["/Delete", "/TN", "Who Lagged", "/F"]);
}

#[test]
fn schtasks_path_with_spaces_quoted() {
    let a = schtasks_create_args(Path::new("C:\\Program Files\\Who Lagged\\who-lagged.exe"));
    assert_eq!(a[4], "\"C:\\Program Files\\Who Lagged\\who-lagged.exe\"");
}
