//! 고치기 전 숫자(spec §1): 검사기 없이 라이브러리만. `match`·`search`는 라이브러리와 같은 식으로 항목마다 새로 컴파일한다.
use serde_json_path::{JsonPath,functions::{LogicalType,ValueType}}; use serde_json::json; use std::time::Instant;
fn old(full:bool,t:&ValueType,r:&ValueType)->LogicalType{ let (Some(t),Some(r))=(t.as_value().and_then(|v|v.as_str()),r.as_value().and_then(|v|v.as_str())) else {return LogicalType::False}; let s=if full{format!("(?R)^({r})$")}else{format!("(?R)({r})")}; regex::Regex::new(&s).is_ok_and(|x|x.is_match(t)).into() }
#[serde_json_path::function(name="oldmatch")] fn om(text:ValueType,rgx:ValueType)->LogicalType{old(true,&text,&rgx)}
#[serde_json_path::function(name="oldsearch")] fn os(text:ValueType,rgx:ValueType)->LogicalType{old(false,&text,&rgx)}
fn ms(f:impl Fn()->usize)->(f64,usize){let t=Instant::now();let n=f();(t.elapsed().as_secs_f64()*1e3,n)}
fn main(){ g::assert_registered(); for n in [12,16,19]{let p=format!("{}@{}","$[?".repeat(n),"]".repeat(n)); println!("1  {n} filters {}B: {:.1} ms",p.len(),ms(||JsonPath::parse(&p).is_ok() as usize).0)}
 let arr=|k:usize|json!({"items":(0..k).map(|i|json!({"id":i,"name":format!("user{i}")})).collect::<Vec<_>>()}); let v=arr(1300);
 for (f,r) in [("match","user5"),("search","user5"),("match","user[0-9]+7"),("search","\\\\w+5"),("search","할인")]{ let a=JsonPath::parse(&format!("$.items[?old{f}(@.name,'{r}')].id")).unwrap(); let b=JsonPath::parse(&format!("$.items[?{f}(@.name,'{r}')].id")).unwrap(); let x=ms(||a.query(&v).len()); let y=ms(||b.query(&v).len()); let z=ms(||b.query(&v).len()); assert!(x.1==y.1); println!("3  {f}(@.name,'{r}') x1300: now {:.2} ms; own first {:.2}, next {:.2} ms",x.0,y.0,z.0) }
 let q=JsonPath::parse("$.items[?$.items[?@.id==-1]]").unwrap(); let(a,b)=(arr(130),arr(1300)); println!("4  whole body per item: {:.3} -> {:.3} ms",ms(||q.query(&a).len()).0,ms(||q.query(&b).len()).0);
 let mut d=json!(1); for _ in 0..22{d=json!([d])} let q=JsonPath::parse(&format!("${}","[0,0]".repeat(22))).unwrap(); let r=ms(||q.query(&d).len()); println!("5  [0,0] x22: {} hits {:.0} ms",r.1,r.0);
}
