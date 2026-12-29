//! Run with cargo run --locked -p sallos-ime-core --example latency.
//! Synthetic, in-memory input only. Report timing, never keys or candidates.
use sallos_ime_core::Composition;
use std::{hint::black_box, time::Instant};

fn main() {
    for (name, codes) in [
        (
            "ordinary",
            &[
                "nihao",
                "srf",
                "shi",
                "xi'an",
                "jintiantianqihenhao",
                "woxihuanxuexizhongwen",
                "zhongwenpinyinshurufa",
            ][..],
        ),
        (
            "96 letters",
            &[
                "zhongguozhongguozhongguozhongguozhongguozhongguozhongguozhongguozhongguozhongguozhongguozhongguo",
            ][..],
        ),
    ] {
        let mut micros = Vec::new();
        for _ in 0..50 {
            for code in codes {
                let mut input = Composition::default();
                for key in code.chars() {
                    let start = Instant::now();
                    assert!(input.push(black_box(key)));
                    black_box(input.candidates());
                    micros.push(start.elapsed().as_micros());
                }
            }
        }
        micros.sort_unstable();
        let count = micros.len();
        println!(
            "{name} ({count} keys) p50={}us p95={}us p99={}us max={}us",
            micros[count / 2],
            micros[count * 95 / 100],
            micros[count * 99 / 100],
            micros[count - 1]
        );
    }
}
