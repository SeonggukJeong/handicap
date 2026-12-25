// 감싼 JSON 16겹(약 2,000겹)을 푼 모양의 맨 안쪽에 120겹 배열을 2,400개 둔 본문. 정규식 준비 시간도 잰다.
use g::path::check; use serde_json::{Value, json}; use serde_json_path::JsonPath; use std::time::Instant;
fn main() {
    g::assert_registered();
    let nest = |mut v: Value, n: usize| { for _ in 0..n { v = json!([v]) } v };
    let body = nest(Value::Array(vec![nest(json!(1), 120); 2400]), 4 + 125 * 15);
    for p in ["$..zz", "$..[?@!=@]", "$..[?@!=@||@!=@||@!=@||@!=@]"] {
        check(p).unwrap();
        let q = JsonPath::parse(p).unwrap();
        let t = Instant::now();
        println!("{p} {} {:?}", q.query(&body).len(), t.elapsed());
    }
    let r = format!("(?R)((?i){})", "[!-\u{10ffff}]".repeat(190));
    let t = Instant::now();
    println!("regex ok={} {:?}", regex::RegexBuilder::new(&r).size_limit(1 << 20).build().is_ok(), t.elapsed());
    std::mem::forget(body);
}
