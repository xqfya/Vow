fn main() {
    let n: usize = 50000000;
    let mut prime = vec![true; n + 1];
    let mut i = 2;
    while i * i <= n {
        if prime[i] {
            let mut j = i * i;
            while j <= n { prime[j] = false; j += i; }
        }
        i += 1;
    }
    let mut count = 0i64;
    for k in 2..n + 1 { if prime[k] { count += 1; } }
    println!("{count}");
}
