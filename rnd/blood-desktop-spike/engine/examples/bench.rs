use std::time::Instant;

use lapcraft_spike_engine::{spike_engine_free, spike_engine_new, spike_render_frame};

fn main() {
    let engine = spike_engine_new(c"site/public/media/demo.mp4".as_ptr());
    assert!(engine != 0);
    let mut pixels = vec![0u8; 960 * 540 * 4];
    let mut step_ms = Vec::with_capacity(780);
    let started = Instant::now();
    for index in 0..780u32 {
        let time_ms = index * 1000 / 30;
        let tick = Instant::now();
        let written = spike_render_frame(engine, time_ms, pixels.as_mut_ptr(), pixels.len());
        assert_eq!(written as usize, pixels.len());
        step_ms.push(tick.elapsed().as_secs_f64() * 1e3);
    }
    let sequential = started.elapsed();
    step_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());

    let mut seek_ms = Vec::new();
    for index in 0..30u32 {
        let time_ms = 26_000 - index * 787;
        let tick = Instant::now();
        let written = spike_render_frame(engine, time_ms, pixels.as_mut_ptr(), pixels.len());
        assert_eq!(written as usize, pixels.len());
        seek_ms.push(tick.elapsed().as_secs_f64() * 1e3);
    }
    seek_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "780 sequential 960x540 frames in {:.2}s ({:.2} ms/frame), p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms",
        sequential.as_secs_f64(),
        sequential.as_secs_f64() * 1e3 / 780.0,
        step_ms[step_ms.len() / 2],
        step_ms[step_ms.len() * 95 / 100],
        step_ms[step_ms.len() - 1],
    );
    println!(
        "30 backward seeks: p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms",
        seek_ms[seek_ms.len() / 2],
        seek_ms[seek_ms.len() * 95 / 100],
        seek_ms[seek_ms.len() - 1],
    );
    spike_engine_free(engine);
}
