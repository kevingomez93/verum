fn fib(n: i64) -> i64 { if n < 2 { n } else { fib(n-1) + fib(n-2) } }
fn main() {
    let get = |key| std::env::var(key).unwrap().parse::<i64>().unwrap();
    let (rounds, n, f, seed) = (get("BENCH_ROUNDS"), get("BENCH_N"), get("BENCH_FIB"), get("BENCH_SEED"));
    let mut total = 0;
    for _ in 0..rounds {
        let mut sum = 0;
        for i in 0..n { sum += i; }
        let mut a = [0; 8];
        for (i, x) in a.iter_mut().enumerate() { *x = seed - i as i64; }
        for j in 0..8 { for k in 0..7-j { if a[k] > a[k+1] { a.swap(k,k+1); } } }
        let weighted: i64 = a.iter().enumerate().map(|(i,x)| (i as i64+1)*x).sum();
        let encoded = format!("{:?}", ["ab","cd"].concat());
        let number: i64 = "42".parse().unwrap();
        total += fib(f) + sum + weighted + encoded.len() as i64 + number;
    }
    println!("{total}");
}
