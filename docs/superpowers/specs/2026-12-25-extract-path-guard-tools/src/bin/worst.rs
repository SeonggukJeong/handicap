use g::path::check; use serde_json_path::JsonPath; use serde_json::{json,Value}; use std::time::Instant;
fn fill(h:&str,w:&str,t:&str,sep:&str)->String{ let mut p=format!("{h}{w}"); while p.len()+sep.len()+w.len()+t.len()<=1000{p+=sep;p+=w} p+t }
fn main(){ g::assert_registered(); let flat=json!({"items":(0..20000).map(|i|json!({"id":i,"n":format!("user{i}"),"t":[{"k":"x"},{"k":"y"}]})).collect::<Vec<_>>()});
 let mut deep=json!((0..250000).map(|i|i%10).collect::<Vec<_>>()); for _ in 0..118{deep=json!([deep])}
 let mut chain=json!(1); for _ in 0..120{chain=json!([chain])} let deepmany=json!((0..4000).map(|_|chain.clone()).collect::<Vec<_>>());
 let bodies:Vec<(&str,Value)>=vec![("flat",flat),("deep",deep),("deepmany",deepmany)]; for(n,v)in &bodies{println!("{n}: {} bytes",v.to_string().len())}
 let l16="*,".repeat(15)+"*"; let four="@!=@||@!=@||@!=@||@!=@";
 let cs=vec![fill("$..[?","@.a","]","||"),fill("$..[?","@[?@[?@[?@.z]]]","]","||"),fill(&format!("$..[?{four}||"),"@.a","]","||"),fill(&format!("$..[?@[?@[?@[?@[?{four}||"),"@.a","]]]]]","||"),format!("$..[{l16}]"),fill(&format!("$..[{l16}]"),".a","",""),fill("$..[?","length(@)>9","]","||"),fill("$..[?","count(@.*)>9","]","||"),fill("$..[?@",".*","]",""),fill("$..[?","value(@)=='a'","]","||"),format!("$..[?{}]",vec!["@.*.*.*.*.*.*.*.*.*.*.*.*";39].join("||"))];
 for p in &cs{ if let Err(e)=check(p){println!("REJECT {e:?} {}",&p[..60.min(p.len())]);continue} let q=JsonPath::parse(p).unwrap(); let mut o=String::new(); for(n,v)in &bodies{let t=Instant::now();let c=q.query(v).len();o+=&format!(" {n} {:.0}ms/{c}",t.elapsed().as_secs_f64()*1e3)} println!("{:4}B {:42}{o}",p.len(),&p.chars().take(40).collect::<String>()); }
 for p in ["$..[*,*][?@.a]","$['a','b'].*","$['a','b']..c","$['a','b'].c[0].d","$[?@.a==@.b]","$..[?@!=@||@!=@||@!=@||@!=@||@!=@]"]{println!("rule {:?} {p}",check(p).map(|_|()))} }
