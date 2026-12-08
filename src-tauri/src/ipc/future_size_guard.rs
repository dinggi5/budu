// 🔴 승인 future 크기 상한(실측 크래시 — 디버그에서 215KB 가 tokio 작업 스레드 스택을 넘쳐 승인 직후 앱이 죽었다).
// 체인·계정 고정 래퍼가 안쪽을 힙에 올리지 않게 되돌리면 여기서 걸린다.

#[test]
fn approval_futures_stay_small() {
    let seen: super::PaymentRequest = serde_json::from_value(serde_json::json!({
        "id": "", "token": "USDC", "to": "", "amount": "0", "memo": "", "created": 0
    }))
    .unwrap();
    let f = super::approve_payment(String::new(), String::new(), None, seen, None);
    let n = std::mem::size_of_val(&f);
    assert!(n < 16 * 1024, "approve_payment future = {n} bytes");
}

// 남은 비동기 경로 — 10초마다 도는 정산 확인, 잔액 조회.
// (자율 승인 `auto_approve_payment` 는 tauri::State 를 받아 테스트에서 못 만든다 — 본체 `job_approve`·`job_work` 는
//  session/mod.rs 가 재고, 체인·계정 래퍼가 박싱하므로 나머지는 작다.)
#[test]
fn background_futures_stay_small() {
    let n = std::mem::size_of_val(&crate::confirm::tick());
    assert!(n < 16 * 1024, "confirm::tick future = {n} bytes");
    let n = std::mem::size_of_val(&crate::balance::get_balances(String::new()));
    assert!(n < 16 * 1024, "get_balances future = {n} bytes");
}
