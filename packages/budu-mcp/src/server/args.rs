// MCP 도구 인자 정의와 선택 인자 JSON 스키마 정리(`plain_optional`).

use schemars::JsonSchema;
use serde::Deserialize;

// 선택 인자의 스키마에서 **null 흔적을 걷어낸다** (`plain_optional`).
//
// 이유: `rmcp 0.16` 은 도구 스키마를 만들 때 `schemars::transform::AddNullable` 을 건다
// (`handler/server/common.rs`). 그 변환은 `Option<u64>` 가 만든 `"type": ["integer","null"]`
// 에서 **`"null"` 을 지우고** `"nullable": true`(OpenAPI 3.0 방언)를 넣는다. 남는 모양이
//     { "type": "integer", "nullable": true, "default": null }
// 인데 `nullable` 은 JSON Schema 2020-12 에 없는 키라 모르는 클라이언트는 그냥 무시한다.
// 그러면 「정수인데 기본값이 null」 이라는 **스스로 모순된 스키마**만 남고, 엄격한 클라이언트는
// 그 필드를 필수처럼 다룬다 — 실측(Claude Code): `agent_id` 를 빼고 `request_payment` 를
// 부르면 `expected "nonoptional", received undefined` 로 **호출 자체가 튕겼다**. 에이전트 번호를
// 모르는 평범한 결제(대다수)가 첫 시도에 실패한다는 뜻이다.
//
// 「빠져도 된다」는 사실은 규격에선 **`required` 목록에 없는 것**으로만 표현하면 된다. 그래서
// 값 스키마 쪽의 null 표현(널 합집합·`default: null`)은 전부 군더더기다 — 걷어낸다.
//
// 🔴 **`Option<T>` 를 스키마에서 감추지 말 것** — 「빠져도 된다」의 근거가 그 타입이다. schemars 는
// `Option` 필드를 알아서 `required` 에서 빼고, serde 는 키가 없으면 `None` 으로 읽는다. 둘 다
// `#[serde(default)]` 없이도 그렇다. 여기 붙어 있는 그 속성은
// 예전부터 있던 것이고 동작을 바꾸지 않는다 — 없다고 필수가 되지 않는다.
// 처음엔 `#[schemars(with = "T")]` 로 갔다가 **선택 인자가 전부 필수로 올라갔다**(리뷰가
// 주석의 원인 설명을 바로잡아 준 자리). `with` 는 schemars 에게 「이건 `Option` 이 아니다」라고
// 말하는 것이라, required 판정까지 같이 뒤집는다. **모양만 고치고 싶을 땐 `transform` 을 쓴다.**
// 🔴 선택 인자를 새로 넣을 땐 `#[schemars(transform = plain_optional)]` 을 빠뜨리지 말 것 —
// 없으면 조용히 옛(모순된) 모양으로 돌아간다. `optional_args_are_plain_in_generated_schema` 가 잡는다.

/// 선택 인자 한 칸의 스키마에서 null 표현을 지운다 — 위 주석의 그 처방.
///
/// `#[schemars(transform = ...)]` 는 **다른 변형이 다 끝난 뒤**(post-mutator) 돌기 때문에,
/// `#[serde(default)]` 가 넣은 `default: null` 도 여기서 확실히 잡힌다. 타입에서 `"null"` 을
/// 먼저 빼 두면 나중에 도는 rmcp 의 `AddNullable` 은 **아무것도 할 게 없어** `nullable` 도 안 붙는다.
fn plain_optional(schema: &mut schemars::Schema) {
    let Some(obj) = schema.as_object_mut() else {
        return;
    };

    // 1) `"default": null` — 타입엔 null 이 없는데 기본값만 null 인 모순을 만드는 주범.
    //    null 이 아닌 진짜 기본값(누가 나중에 `#[serde(default = "...")]` 로 넣을 수 있다)은 둔다.
    if obj.get("default").is_some_and(serde_json::Value::is_null) {
        obj.remove("default");
    }

    // 2) `"type": ["integer","null"]` → `"integer"`. 값이 하나만 남으면 배열이 아니라 문자열로
    //    적는다 — 규격상 둘 다 맞지만, 한 칸짜리 배열은 읽는 쪽에서 실수를 부른다.
    if let Some(ty) = obj.get_mut("type") {
        if let Some(arr) = ty.as_array() {
            let mut kept: Vec<serde_json::Value> =
                arr.iter().filter(|v| *v != "null").cloned().collect();
            // 널만 허용하던 칸(선택 인자엔 없을 모양)은 건드리지 않는다 — 지우면 「아무 타입이나」가 된다.
            if !kept.is_empty() && kept.len() < arr.len() {
                *ty = if kept.len() == 1 {
                    kept.remove(0)
                } else {
                    serde_json::Value::Array(kept)
                };
            }
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct HistoryArgs {
    /// How many recent entries to return (default 20, max 200).
    #[serde(default)]
    #[schemars(transform = plain_optional)]
    pub(super) limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct X402Args {
    /// URL of the paid resource to fetch (http/https).
    pub(super) url: String,
    /// HTTP method: GET (default), POST, PUT, PATCH or DELETE. Many paid APIs (search, image
    /// generation) take POST with a JSON body. The paid retry uses the same method.
    #[serde(default)]
    #[schemars(transform = plain_optional)]
    pub(super) method: Option<String>,
    /// Extra request headers as a JSON object of name → value. Payment headers, Host,
    /// Content-Length and connection headers are set by the wallet and are refused here.
    /// The paid retry sends the same headers.
    #[serde(default)]
    #[schemars(transform = plain_optional)]
    pub(super) headers: Option<std::collections::BTreeMap<String, String>>,
    /// JSON object sent as the request body (not allowed with GET). Content-Type defaults to
    /// application/json. The paid retry sends exactly the same body.
    #[serde(default)]
    #[schemars(transform = plain_optional)]
    pub(super) body: Option<serde_json::Map<String, serde_json::Value>>,
    /// What the payment is for — the user reads this in the approval window, so fill it in.
    #[serde(default)]
    #[schemars(transform = plain_optional)]
    pub(super) memo: Option<String>,
    /// The project this payment belongs to — a short, stable label for the whole task, e.g.
    /// "HMM Oslo 12/18 Busan arrival prep". Use the SAME string for every payment of one task:
    /// the wallet groups them in history and receipts, and if the user grants a budget for the project
    /// in the approval window, later payments with this exact label (to sellers already approved,
    /// within the budget) go through without asking again. It is only a label, never a permission.
    #[serde(default)]
    #[schemars(transform = plain_optional)]
    pub(super) job: Option<String>,
    /// Skip the wallet's response cache and buy a fresh copy. By default, a plain GET this AI already
    /// paid for is answered from its cache for as long as the seller allows (its Cache-Control max-age),
    /// at no cost — the result then says `status: "cached"` with the amount `saved`.
    #[serde(default)]
    #[schemars(transform = plain_optional)]
    pub(super) fresh: Option<bool>,
    /// Confidential business metadata (vessel name, B/L, invoice ID, API params, etc., up to 2 KiB UTF-8, LF/tab only).
    /// NEVER written on-chain in plaintext: in SHA-256 mode Budu publishes a salted commitment hash (preventing plaintext
    /// display, verifiable by anyone who knows the exact text); in X25519 mode Budu encrypts it so only holders of the
    /// audit secret key can decrypt it locally in Budu Verify.
    #[serde(default)]
    #[schemars(transform = plain_optional)]
    pub(super) biz_meta: Option<String>,
}
