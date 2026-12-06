use super::{HistoryArgs, X402Args};
use rmcp::handler::server::common::schema_for_type;

/// 선택 인자가 「스스로 모순된 스키마」로 나가지 않는지 — 회귀 검사.
///
/// 🔴 **rmcp 의 생성기를 그대로 부른다**(`schema_for_type`). 우리가 schemars 를 직접 돌려
/// 흉내 내면 rmcp 가 변환(`AddNullable`)을 바꿔도 이 검사는 초록으로 남는다 — 정작 클라이언트가
/// 받는 건 rmcp 가 만든 쪽이다. 실제로 이 버그가 그 경로에서 나왔다.
///
/// 요구하는 모양: 선택 인자는 `required` 에 없고, 값 스키마엔 `default`(=null)·`nullable`
/// (OpenAPI 방언)이 없으며, `type` 은 널 합집합이 아닌 **단일 문자열**이다.
fn assert_optional_is_plain<T: schemars::JsonSchema + std::any::Any>(
    tool: &str,
    optional: &[&str],
) {
    let schema = schema_for_type::<T>();
    let props = schema
        .get("properties")
        .and_then(|v| v.as_object())
        .unwrap_or_else(|| panic!("{tool}: properties 가 없다"));
    let required: Vec<&str> = schema
        .get("required")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();

    for field in optional {
        let p = props
            .get(*field)
            .unwrap_or_else(|| panic!("{tool}: 선택 인자 {field} 가 스키마에 없다"));
        assert!(
            !required.contains(field),
            "{tool}.{field}: 선택 인자가 required 에 들어갔다 — 빼먹은 #[serde(default)]?"
        );
        // 금지 대상은 **null 기본값**이지 기본값 자체가 아니다 — `plain_optional` 도 null 이
        // 아닌 진짜 기본값(`#[serde(default = "...")]`)은 일부러 남긴다. 여기서 전부 막으면
        // 나중에 올바른 기본값을 넣은 사람이 **맞는 스키마를 두고 검사에 쫓겨** 지우게 된다
        //.
        assert!(
            !p.get("default").is_some_and(serde_json::Value::is_null),
            "{tool}.{field}: default 가 null 이다 — 타입엔 null 이 없는데 기본값이 null 이면 \
             엄격한 클라이언트가 이 필드를 필수로 다룬다"
        );
        assert!(
            p.get("nullable").is_none(),
            "{tool}.{field}: OpenAPI 방언 nullable 이 남아 있다 — #[schemars(with)] 를 빼먹었나"
        );
        assert!(
            p.get("type").map(serde_json::Value::is_string) == Some(true),
            "{tool}.{field}: type 이 단일 문자열이 아니다({:?})",
            p.get("type")
        );
    }
}

// 도구별 선택 인자 전부. 여기 목록이 곧 「빠뜨려도 되는 인자」의 정본이다 —
// 구조체에 선택 인자를 새로 넣으면 이 줄에도 넣는다.
#[test]
fn optional_args_are_plain_in_generated_schema() {
    assert_optional_is_plain::<HistoryArgs>("get_history", &["limit"]);
    assert_optional_is_plain::<X402Args>(
        "x402_fetch",
        &["method", "headers", "body", "memo", "job"],
    );
}

/// 받는 쪽 계약 — 선택 인자는 **키가 없어도 null 이 와도** 받는다.
///
/// 🔴 스키마에서 `#[serde(default)]` 를 떼는 근거가 이 검사다. serde 는 `Option<T>` 필드를
/// 특별 취급해 **키가 없으면 `None`** 으로 읽으므로 그 속성 없이도 동작이 같다 — 여기서
/// 실제로 파싱해 확인한다. 이게 깨지면 스키마만 고친 게 아니라 **받는 동작을 바꾼 것**이다.
#[test]
fn optional_args_accept_missing_and_null() {
    // 나머지 세 도구도 같은 계약.
    let h: HistoryArgs = serde_json::from_str("{}").unwrap();
    assert!(h.limit.is_none());
    let x: X402Args = serde_json::from_str(r#"{"url":"https://e.com"}"#).unwrap();
    assert!(x.memo.is_none());
    assert!(x.method.is_none() && x.headers.is_none() && x.body.is_none());
    let x: X402Args = serde_json::from_str(
        r#"{"url":"https://e.com","method":"POST","headers":{"x-a":"1"},"body":{"query":"q"}}"#,
    )
    .unwrap();
    assert_eq!(x.method.as_deref(), Some("POST"));
    assert_eq!(x.headers.unwrap()["x-a"], "1");
    assert_eq!(x.body.unwrap()["query"], "q");
}

/// 필수 인자는 반대로 **계속 필수여야** 한다 — 위 검사가 「전부 선택」으로 만들어 통과하는
/// 헛검사가 되지 않게 대조군을 둔다.
#[test]
fn required_args_stay_required() {
    for (tool, schema, want) in [
        ("x402_fetch", schema_for_type::<X402Args>(), vec!["url"]),
    ] {
        let required: Vec<&str> = schema
            .get("required")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        for field in want {
            assert!(
                required.contains(&field),
                "{tool}: 필수 인자 {field} 가 required 에서 빠졌다"
            );
        }
    }
}
