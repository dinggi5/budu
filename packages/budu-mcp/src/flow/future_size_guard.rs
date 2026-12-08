#[test]
fn x402_flow_future_stays_small() {
    let req = crate::fetch::FetchRequest::default();
    let f = super::run_x402("http://localhost/", &req, None, None, false, None);
    let n = std::mem::size_of_val(&f);
    eprintln!("run_x402 future = {n} bytes");
    assert!(n < 16 * 1024, "run_x402 future = {n} bytes");
}

// 나머지 도구 경로도 — 잔액 조회·승인 기다리기.
#[test]
fn other_tool_futures_stay_small() {
    let n = std::mem::size_of_val(&crate::wallet::get_balances(""));
    assert!(n < 16 * 1024, "get_balances future = {n} bytes");
    let n = std::mem::size_of_val(&crate::payment::await_result("", std::time::Duration::ZERO));
    assert!(n < 16 * 1024, "await_result future = {n} bytes");
    let n = std::mem::size_of_val(&crate::payment::ensure_app_alive());
    assert!(n < 16 * 1024, "ensure_app_alive future = {n} bytes");
}
