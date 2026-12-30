use agentic_loop::bench::{check, deterministic, parse_args, report};
use agentic_loop::json;
#[test]
fn deterministic_same_seed() {
    let (a, fa) = deterministic(false);
    let (b, fb) = deterministic(false);
    assert!(fa.is_empty() && fb.is_empty());
    assert_eq!(json::stringify(&a).unwrap(), json::stringify(&b).unwrap());
}
#[test]
fn baseline_check_and_cli_parse() {
    let (report, failures) = report(false);
    assert!(failures.is_empty());
    assert!(check(&report, &report, false).is_empty());
    assert!(parse_args(&["--quick".into(), "--json".into()]).is_ok());
    assert!(parse_args(&["--bogus".into()]).is_err());
}
