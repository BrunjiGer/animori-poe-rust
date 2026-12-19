//! Canonical clipboard shapes. A number embedded in a name or condition is not a roll.
use super::{BlockReason, CATALOG, NUMBER, TAG, RANGE, ROLL_RANGE, normalize};
use std::{collections::{HashMap, HashSet}, sync::LazyLock};

struct Entry {
    id: String,
    slots: Vec<Option<f64>>,
}
#[derive(Default)]
struct Shapes {
    fixed: HashMap<String, Vec<Entry>>,
    multi: HashSet<String>,
}
fn slots(text:&str)->(String,Vec<Option<f64>>) {
    static TOKEN:LazyLock<regex::Regex>=LazyLock::new(||regex::Regex::new(r"#|[+-]?[0-9]+(?:[.,][0-9]+)?").unwrap());
    let slots=TOKEN.find_iter(text).map(|x|x.as_str().replace(',',".").parse::<f64>().ok()).collect();
    (normalize(&NUMBER.replace_all(text,"#")),slots)
}
static SHAPES:LazyLock<Shapes>=LazyLock::new(|| {
    let mut index=Shapes::default();
    for (id,fixed,values,multi) in &CATALOG.data {
        if !multi.is_empty() {index.multi.insert(multi.clone());}
        if !fixed.is_empty() {
            index.fixed.entry(fixed.clone()).or_default().push(Entry{id:id.clone(),slots:values.clone()});
        }
    }
    index
});
pub(super) fn join<'a>(lines: impl IntoIterator<Item=&'a str>) -> Vec<String> {
    let lines:Vec<_>=lines.into_iter().collect();
    let mut out=Vec::new();
    let mut i=0;
    while i<lines.len() {
        let mut s=lines[i].trim().to_owned();
        let mut best=None;
        if !s.starts_with("----") && !s.starts_with('{') && !s.is_empty() && !SHAPES.multi.is_empty() {
            for step in 1..=3 {
                let Some(t)=lines.get(i+step) else {break};
                if t.starts_with("----")||t.starts_with('{')||t.is_empty()||TAG.is_match(&s)||s.len()+t.len()>1199 {break;}
                s.push('\n');s.push_str(t.trim());
                let raw=TAG.replace(&s,"");
                let clean=ROLL_RANGE.replace_all(&raw,"$1");
                let clean=RANGE.replace_all(&clean,"$1");
                if SHAPES.multi.contains(&super::trade_key(&normalize(&NUMBER.replace_all(&clean,"#")))) {
                    best=Some((s.clone(),step));
                }
            }
        }
        match best {Some((text,n))=>{out.push(text);i+=n;},None=>out.push(lines[i].to_owned())}
        i+=1;
    }
    out
}
type Choice=Result<Option<(&'static str,Vec<f64>)>,BlockReason>;
pub(super) fn literal(kind:&str,key:&str,clean:&str,identity:Option<(&str,&str)>)->Choice {
    let k=super::trade_key(&format!("{kind}|{key}"));
    let Some(candidates)=SHAPES.fixed.get(&k) else{return Ok(None)};
    // Only a verified full caption can distinguish two identical fixed lines.
    // Keep the catalogue's slot validation and never treat constants as rolls.
    let verified=identity.and_then(|pair|super::unique_proof::exact(pair,kind,&normalize(clean)));
    let (_,values)=slots(clean);
    let mut found=None;
    for c in candidates {
        if verified.is_some_and(|id| c.id!=id) || c.slots.len()!=values.len(){continue;}
        let mut variable=Vec::new();
        if !c.slots.iter().zip(&values).all(|(expected,actual)|match (expected,actual) {
            (Some(x),Some(y))=>x==y,
            (None,Some(x))=>{variable.push(*x);true},
            _=>false,
        }) {continue;}
        let pair=(c.id.as_str(),variable);
        if found.as_ref().is_some_and(|f|f!=&pair)
            || (verified.is_none() && CATALOG.ids.get(&k).is_some_and(|id|id.as_deref()!=Some(pair.0))) {
            return Err(BlockReason::Ambiguous);
        }
        found=Some(pair);
    }
    // A known shape with an unrecognized literal is evidence of a different
    // variant, unless a separate generic stat covers that shape explicitly.
    if found.is_none() && !CATALOG.ids.contains_key(&k) {return Err(BlockReason::UnverifiedVariant)}
    Ok(found)
}
