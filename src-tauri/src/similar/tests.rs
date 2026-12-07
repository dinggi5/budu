use super::*;

const BASE_A: &str = "HAgk14JpMQLgt6rVgv7cBQFJWFto5Dqxi472uT3DKpqk";
const UNRELATED: &str = "oeYf6KAJkLYhBuR8CiGc6L4D4Xtfepr85fuDgA9kq96";

/// `base` 의 가운데 구간을 바꿔 같은 앞 `keep_pre`·뒤 `keep_suf` 글자를 갖는 다른 유효 32바이트 주소를 만든다.
fn craft_lookalike(base: &str, keep_pre: usize, keep_suf: usize) -> String {
    let alphabet = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    let mut buf = base.as_bytes().to_vec();
    let len = buf.len();
    for ch in alphabet {
        buf[keep_pre] = *ch;
        buf[keep_pre + 1] = alphabet[(*ch as usize + 7) % alphabet.len()];
        buf[len - keep_suf - 1] = alphabet[(*ch as usize + 13) % alphabet.len()];
        let s = std::str::from_utf8(&buf).unwrap().to_string();
        if s != base && parse_pubkey(&s).is_some() {
            return s;
        }
    }
    panic!("유효한 유사 주소를 만들지 못했습니다");
}

#[test]
fn detects_prefix_and_suffix_poisoning_and_ignores_exact_or_unrelated() {
    let poison_4_4 = craft_lookalike(BASE_A, 4, 4);
    let poison_3_3 = craft_lookalike(BASE_A, 3, 3);
    assert_eq!(similarity(BASE_A, BASE_A), None);
    assert_eq!(similarity(UNRELATED, BASE_A), None);
    assert_eq!(similarity("not-a-pubkey", BASE_A), None);

    let (pre4, suf4) = similarity(&poison_4_4, BASE_A).expect("4+4 유사 주소를 잡아야 한다");
    assert!(pre4 >= 4 && suf4 >= 4);
    let (pre3, suf3) = similarity(&poison_3_3, BASE_A).expect("3+3 유사 주소를 잡아야 한다");
    assert!(pre3 >= 3 && suf3 >= 3);
}

#[test]
fn detects_single_char_case_flip_anywhere() {
    // 첫 글자 대소문자만 바꿔도 32바이트로 풀리는 다른 주소라면 잡아내야 한다.
    let flipped = (0..BASE_A.len())
        .filter_map(|i| {
            let c = BASE_A.as_bytes()[i] as char;
            let t = if c.is_ascii_lowercase() {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            };
            (t != c).then(|| format!("{}{}{}", &BASE_A[..i], t, &BASE_A[i + 1..]))
        })
        .find(|f| parse_pubkey(f).is_some())
        .expect("대소문자 하나 바꾼 유효 주소가 있어야 한다");
    assert!(similarity(&flipped, BASE_A).is_some());
}

#[test]
fn deduplicates_corpus_by_priority_and_sorts_best_first() {
    let poison = craft_lookalike(BASE_A, 4, 4);
    let corpus = vec![
        CorpusEntry { address: BASE_A.into(), source: "send", label: String::new() },
        CorpusEntry { address: BASE_A.into(), source: "payment", label: "api.port.kr".into() },
        CorpusEntry { address: BASE_A.into(), source: "whitelist", label: String::new() },
        CorpusEntry { address: BASE_A.into(), source: "account", label: "계정 1".into() },
        CorpusEntry { address: UNRELATED.into(), source: "whitelist", label: String::new() },
    ];
    let found = find_similar_in(&poison, &corpus);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].address, BASE_A);
    assert_eq!(found[0].source, "account");
    assert_eq!(found[0].label, "계정 1");
}

#[test]
fn autopay_blocks_similar_and_fails_closed_on_corrupted_corpus() {
    let d = crate::store::test_dir::use_temp("similar-autopay");
    let poison = craft_lookalike(BASE_A, 4, 4);
    let chain_id = active_chain().chain_id;
    let trusted_path = d.0.join(crate::policy::chain_file_name(chain_id, "trusted"));

    // 빈 코퍼스에서는 정상 통과.
    assert!(!autopay_needs_human(&poison));

    // 화이트리스트에 원본 주소를 넣으면 유사 주소는 자율 결제가 막힌다(원본 자신은 통과).
    std::fs::write(&trusted_path, serde_json::to_string(&vec![BASE_A]).unwrap()).unwrap();
    assert!(autopay_needs_human(&poison));
    assert!(!autopay_needs_human(BASE_A));
    assert!(!autopay_needs_human(UNRELATED));

    // 코퍼스 파일이 깨지면 관련 없는 주소라도 fail-closed 로 사람 승인에 넘긴다.
    std::fs::write(&trusted_path, "{broken json").unwrap();
    assert!(autopay_needs_human(UNRELATED));
}

#[test]
fn detects_multi_case_flips_and_sealed_trusted_and_partial_archive_damage() {
    // 1) 대소문자만 3곳 이상 다른 유효 주소도 앞·뒤 독립 계산으로 탐지한다.
    let letters: Vec<usize> = BASE_A
        .bytes()
        .enumerate()
        .filter(|(_, b)| b.is_ascii_alphabetic())
        .map(|(i, _)| i)
        .collect();
    let mut multi_flip = None;
    'outer: for i in 0..letters.len() {
        for j in (i + 1)..letters.len() {
            for k in (j + 1)..letters.len() {
                let mut buf = BASE_A.as_bytes().to_vec();
                for idx in [letters[i], letters[j], letters[k]] {
                    buf[idx] = if buf[idx].is_ascii_lowercase() {
                        buf[idx].to_ascii_uppercase()
                    } else {
                        buf[idx].to_ascii_lowercase()
                    };
                }
                let s = std::str::from_utf8(&buf).unwrap().to_string();
                if s != BASE_A && parse_pubkey(&s).is_some() {
                    multi_flip = Some(s);
                    break 'outer;
                }
            }
        }
    }
    let multi = multi_flip.expect("대소문자 3곳 바꾼 유효 주소가 있어야 한다");
    assert!(similarity(&multi, BASE_A).is_some());

    // 2) 디스크 화이트리스트에서 빠져도 설정 보호 서명 원본(extra_trusted)에 있으면 차단한다.
    let d = crate::store::test_dir::use_temp("similar-sealed-archive");
    let poison = craft_lookalike(BASE_A, 4, 4);
    assert!(!autopay_needs_human_with(&poison, None));
    assert!(autopay_needs_human_with(&poison, Some(&[BASE_A.to_string()])));

    // 3) 보관 파일에 깨진 줄이 있어도 본 파일의 정상 결제 주소 비교 결과와 unreadable: true 를 함께 돌려준다.
    let chain_id = active_chain().chain_id;
    let hot = d.0.join(crate::policy::chain_file_name(chain_id, "history"));
    let archive = crate::policy::history_archive_path(&hot);
    let hot_entry = serde_json::json!([{
        "ts": 1_800_000_000u64,
        "token": "USDC",
        "to": BASE_A,
        "amount": "0.01",
        "status": "settled",
        "detail": "sig",
        "resource": "https://api.port.kr/wave"
    }]);
    std::fs::write(&hot, hot_entry.to_string()).unwrap();
    std::fs::write(&archive, "{corrupted-archive-line\n").unwrap();

    let res = check_similar_address(poison.clone(), Some(chain_id), Some(0));
    assert!(res.unreadable);
    assert_eq!(res.matches.len(), 1);
    assert_eq!(res.matches[0].address, BASE_A);
    assert_eq!(res.matches[0].label, "api.port.kr");

    // 4) 과도하게 긴 비정상 입력은 디코딩 없이 즉시 빈 결과.
    let huge = "1".repeat(10_000);
    let res = check_similar_address(huge, Some(chain_id), Some(0));
    assert!(res.matches.is_empty());
    assert!(!res.unreadable);
}
