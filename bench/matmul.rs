fn make(n: usize, k: f64) -> Vec<f64> {
    let mut m = vec![0.0; n * n];
    for i in 0..n { for j in 0..n { m[i * n + j] = k * (i as i64 - j as i64) as f64 * (i + j) as f64; } }
    m
}
fn main() {
    let n = 900;
    let (a, b) = (make(n, 0.5), make(n, 0.25));
    let mut c = vec![0.0; n * n];
    for i in 0..n { for k in 0..n {
        let x = a[i * n + k];
        for j in 0..n { c[i * n + j] += x * b[k * n + j]; }
    } }
    println!("{}", c[n * n / 2 + n / 2] as i64);
}
