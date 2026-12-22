enum Tree { Leaf, Node(Box<Tree>, Box<Tree>) }
use Tree::*;
fn build(d: i64) -> Tree { if d == 0 { Leaf } else { Node(Box::new(build(d - 1)), Box::new(build(d - 1))) } }
fn count(t: &Tree) -> i64 { match t { Leaf => 1, Node(l, r) => 1 + count(l) + count(r) } }
fn main() {
    let mut total = 0;
    for _ in 0..40 { total += count(&build(16)); }
    println!("{total}");
}
