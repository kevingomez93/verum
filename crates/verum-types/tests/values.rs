use verum_diagnostics::{FileId, SourceFile};
use verum_lexer::lex;
use verum_parser::parse;
use verum_types::{Type, check};

fn inspect(src: &str) -> Vec<&'static str> {
    let file = SourceFile::new(FileId(4), src);
    let ast = parse(&file, &lex(&file));
    assert!(ast.errors.is_empty(), "{src} {:?}", ast.errors);
    check(&ast)
        .err()
        .unwrap_or_default()
        .iter()
        .map(|d| {
            assert!(file.slice(d.span).is_some());
            d.code
        })
        .collect()
}

fn reject(src: &str, code: &str) {
    let codes = inspect(src);
    assert!(codes.contains(&code), "{src}: {codes:?}");
}

#[test]
fn field_names_layout_and_generic_arity() {
    for (src, code) in [
        ("struct A{x:i32,x:String}", "E0201"),
        ("struct A<T,T>{x:T}", "E0201"),
        ("struct A{x:Missing}", "E0200"),
        ("struct A{x:B} struct B{y:A}", "E0242"),
        ("struct A<T>{x:Option<A<T>>}", "E0242"),
        ("struct A<T>{x:T} fn f(x:A){}", "E0241"),
        ("struct A{x:i32} fn f(){let a=A{x:1,x:2};}", "E0244"),
        ("struct A{x:i32,y:bool} fn f(){let a=A{x:1};}", "E0244"),
        ("struct A{x:i32} fn f(a:A){println(a.y);}", "E0244"),
        ("struct A{x:i32} fn f(a:A){println(a);}", "E0212"),
        ("fn f(x:Result<i32>){}", "E0241"),
        ("fn f(){let x=Err(42);}", "E0241"),
        ("fn f(){let x:Option<String>=Some(42);}", "E0210"),
        ("fn f(){let x:Option<i32>=Option::Unknown;}", "E0243"),
    ] {
        reject(src, code);
    }
}

#[test]
fn exhaustive_arms_reject_wrong_tags_arities_and_result_types() {
    for (arms, code) in [
        ("Some(x)=>x", "E0246"),
        ("Some(x)=>x,Some(y)=>y,None=>0", "E0247"),
        ("_=>0,None=>1", "E0247"),
        ("Some=>0,None=>1", "E0245"),
        ("Some(a,b)=>a,None=>0", "E0245"),
        ("Result::Ok(x)=>x,_=>0", "E0245"),
        ("Some(x)=>x,None=>false", "E0210"),
        ("Some(x)=>x,None=>x", "E0202"),
        ("", "E0246"),
    ] {
        reject(
            &format!("fn f(o:Option<i32>)->i32{{match o {{{arms}}}}}"),
            code,
        );
    }
    reject("fn f(x:bool)->i32{match x {true=>1}}", "E0246");
    reject("fn f(x:i32)->bool{match x {_=>false}}", "E0245");
    assert!(inspect("fn f(x:bool)->i32{match x {true=>1,false=>0}}").is_empty());
}

#[test]
fn generic_bodies_are_checked_even_without_callers() {
    reject("fn wrong<T>(x:T)->T{return false;}", "E0210");
    reject("fn wrong<T>(x:T)->T{return x+x;}", "E0211");
    reject("fn f<T>(x:T){} fn main(){f::<i8>(256);}", "E0230");
    reject("fn f<T>(x:T,y:T){} fn main(){f(true,1);}", "E0210");
    reject("fn f<T>(x:T){f([x]);} fn main(){f(1);}", "E0242");
    reject("fn main<T>(){}", "E0206");
}

#[test]
fn specialization_deduplicates_and_substitutes_nested_calls() {
    let src = "struct Box<T>{value:T}
        fn unwrap<T>(x:Box<T>)->T{return x.value;}
        fn pass<T>(x:T)->T{return unwrap(Box{value:x});}
        fn main(){let v:u8=pass(2);println(pass(v),pass(true),pass(false));}";
    let file = SourceFile::new(FileId(3), src);
    let parsed = parse(&file, &lex(&file));
    let typed = check(&parsed).unwrap();
    let names = typed
        .instances
        .iter()
        .map(|i| i.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "main",
            "pass<u8>",
            "pass<bool>",
            "unwrap<u8>",
            "unwrap<bool>"
        ]
    );
    assert_eq!(typed.instances[3].ty(Type::Param(0)), Type::U8);
}

#[test]
fn arrays_enforce_lengths_initialization_indices_and_mutability() {
    for (src, code) in [
        ("let a=[1,false];", "E0210"),
        ("let a:[i32;3]=[1,2];", "E0210"),
        ("let a=[];", "E0241"),
        ("let a=[0];println(a[-1]);", "E0248"),
        ("let a=[1];println(a[1]);", "E0248"),
        ("let a=[1];println(a[false]);", "E0210"),
        ("let a=[1];a[0]=2;", "E0220"),
        ("let mut a:[i32;2];a[0]=1;", "E0221"),
        ("let mut a=[1];a[0]/=0;", "E0232"),
        ("let a:[i8;65537];", "E0242"),
    ] {
        reject(&format!("fn main(){{{src}}}"), code);
    }
    assert!(inspect("fn f(){let a:[u8;0]=[];let b:[[u8;1];2]=[[1],[2]];}").is_empty());
}

#[test]
fn module_imports_do_not_leak_across_scopes() {
    reject("mod a {fn f(){}} fn main(){f();}", "E0203");
    reject("mod a {fn f(){}} use a::missing;", "E0250");
    reject(
        "mod a {fn f(){}} mod b{fn f(){}} use a::f;use b::f;",
        "E0251",
    );
    reject("mod a{} mod a{}", "E0201");
    assert!(inspect("mod a {fn f(){}} mod b{use a::f;fn g(){f();}} fn main(){b::g();}").is_empty());
}

#[test]
fn check_finite_inhabitants_and_normal_forms() {
    reject("fn f(){let i:Fin<_2>=1;}", "E0260");
    reject("fn f(){let p:Eq<65536*65536,0>=refl();}", "E0260");
    for n in 0..=12 {
        for k in 0..=12 {
            let src = format!("fn f(){{let i:Fin<{n}>= {k};}}");
            assert_eq!(inspect(&src).is_empty(), k < n, "{src}");
            let proof = format!("fn f(){{let p:Eq<({n}+{k})*2,{n}*2+{k}*2>=refl();}}");
            assert!(inspect(&proof).is_empty(), "{proof}");
        }
    }
}
