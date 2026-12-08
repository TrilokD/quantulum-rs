//! Standalone optimized-release benchmark & scalability runner for `quantulum-rs`.
//! Supports warm single-threaded workloads, multi-scale batch throughput (1..1,000,000),
//! document size / density scaling, multi-thread throughput (1, 2, 4, 8 threads),
//! and cold initialization measurements.

use std::hint::black_box;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use quantulum_rs::{
    Quantity, QuantulumParser, Registry, RegistryBuilder, inline_parse, inline_parse_and_expand,
    parse,
};

fn shared_corpus() -> [&'static str; 10] {
    [
        "The cable is 12.5 km long.",
        "twenty six million and seventy two hundred metres",
        "Cruising at 450 km/h with 45 N·m torque and 5.5 kg/cm³.",
        "Between 5 and 10 mm at 12.5 +/- 0.25 kg (-8 to -2 °C).",
        "Capacitor rated at 12.5 F while oven operates at 350 F.",
        "α-quartz wafer 100 µm at ΔT = 5.0 °C (Москва), 5.5×10⁻³ N/mm².",
        "Total profit reached $4.2B after ($120) fee and 19% withholding.",
        "Battery capacity 65 Wh, weight 1.35 kg, screen 15.6 inches.",
        "Flow rate 18.5 L/min at 16 bar and 2.45 GHz RF power 150 mW.",
        "Meet at 5 pm in Chennai near Room 42A12 without any units.",
    ]
}

fn measure_iters<F: FnMut()>(iters: usize, mut f: F) -> f64 {
    let t0 = Instant::now();
    for _ in 0..iters {
        f();
    }
    t0.elapsed().as_secs_f64()
}

fn main() {
    if let Ok(phase) = std::env::var("QUANTULUM_MEM_PHASE") {
        match phase.as_str() {
            "registry" => {
                let r = Registry::default_en_us().unwrap();
                black_box(&r);
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            "parser" => {
                let p = QuantulumParser::new().unwrap();
                black_box(&p);
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            "workload" => {
                let p = QuantulumParser::new().unwrap();
                let c = shared_corpus();
                let mut total = 0usize;
                for i in 0..100_000 {
                    total += p.parse(black_box(c[i % c.len()])).unwrap().len();
                }
                black_box(total);
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            _ => {}
        }
        return;
    }

    // 1. Cold first-time initialization (fresh process!)
    let t_cold_reg = Instant::now();
    let cold_reg = Registry::default_en_us().unwrap();
    let cold_reg_ms = t_cold_reg.elapsed().as_secs_f64() * 1e3;
    black_box(&cold_reg);

    let t_cold_shared = Instant::now();
    let _ = Registry::shared_en_us().unwrap();
    let cold_shared_ms = t_cold_shared.elapsed().as_secs_f64() * 1e3;

    let t_cold_parser = Instant::now();
    let parser = Arc::new(QuantulumParser::new().unwrap());
    let cold_parser_ms = t_cold_parser.elapsed().as_secs_f64() * 1e3;

    println!(
        "COLD_INIT: default_reg={cold_reg_ms:.3} ms, shared_en_us_first={cold_shared_ms:.3} ms, parser_new={cold_parser_ms:.3} ms"
    );

    // 2. Warm 15 workloads
    let long_doc = "Laser wavelength 532 nm, pulse energy 1.2 mJ, pressure 150 kPa. ".repeat(75);
    let multi_doc = "5 kg, 12.5 km/h, 350 F, $4.2B, 250 ml, ".repeat(5);
    let unicode_doc =
        "α-quartz wafer width 100 µm at ΔT = 5.0 °C (Москва), 5.5×10⁻³ N/mm² and 2⁴ Ω.";
    let custom_units = r#"{
        "smoot": {
            "surfaces": ["smoot"],
            "symbols": ["smt"],
            "entity": "length",
            "dimensions": []
        }
    }"#;
    let custom_reg = Arc::new(
        RegistryBuilder::new("en_US")
            .with_custom_units_json(custom_units)
            .build()
            .unwrap(),
    );
    let custom_parser = QuantulumParser::builder()
        .registry(custom_reg)
        .build()
        .unwrap();
    let sample_qty = parse("12.5 km").unwrap().into_iter().next().unwrap();
    let sample_json = sample_qty.to_json(true, true).unwrap();

    // Warmup
    let corpus = shared_corpus();
    for s in &corpus {
        black_box(parser.parse(s).unwrap());
    }

    type BenchCase<'a> = (&'static str, usize, Box<dyn FnMut() + 'a>);
    let cases: Vec<BenchCase<'_>> = vec![
        (
            "01_default_registry_init",
            20,
            Box::new(|| {
                black_box(Registry::default_en_us().unwrap());
            }),
        ),
        (
            "02_shared_registry_get",
            100_000,
            Box::new(|| {
                black_box(Registry::shared_en_us().unwrap());
            }),
        ),
        (
            "03_parser_construction",
            100,
            Box::new(|| {
                black_box(QuantulumParser::new().unwrap());
            }),
        ),
        (
            "04_simple_unambiguous",
            2_000,
            Box::new(|| {
                black_box(
                    parser
                        .parse(black_box("The cable is 12.5 km long."))
                        .unwrap(),
                );
            }),
        ),
        (
            "05_spelled_out",
            2_000,
            Box::new(|| {
                black_box(
                    parser
                        .parse(black_box(
                            "two and one-half metres plus three hundred fifty grams",
                        ))
                        .unwrap(),
                );
            }),
        ),
        (
            "06_compound_units",
            2_000,
            Box::new(|| {
                black_box(
                    parser
                        .parse(black_box("Speed 450 km/h, torque 45 N·m, flux 20 Wh/m²."))
                        .unwrap(),
                );
            }),
        ),
        (
            "07_ranges_uncertainties",
            2_000,
            Box::new(|| {
                black_box(
                    parser
                        .parse(black_box(
                            "Between 5 and 10 mm with 12.5 +/- 0.25 kg and -8 to -2 °C.",
                        ))
                        .unwrap(),
                );
            }),
        ),
        (
            "08_ambiguous_contextual",
            2_000,
            Box::new(|| {
                black_box(
                    parser
                        .parse(black_box(
                            "Capacitor rated at 12.5 F while oven operates at 350 F.",
                        ))
                        .unwrap(),
                );
            }),
        ),
        (
            "09_long_document_4_5kb",
            100,
            Box::new(|| {
                black_box(parser.parse(black_box(&long_doc)).unwrap());
            }),
        ),
        (
            "10_multi_quantity_25x",
            200,
            Box::new(|| {
                black_box(parser.parse(black_box(&multi_doc)).unwrap());
            }),
        ),
        (
            "11_unicode_heavy",
            1_000,
            Box::new(|| {
                black_box(parser.parse(black_box(unicode_doc)).unwrap());
            }),
        ),
        (
            "12_custom_registry_parse",
            2_000,
            Box::new(|| {
                black_box(
                    custom_parser
                        .parse(black_box("The Harvard Bridge is 364.4 smoots long."))
                        .unwrap(),
                );
            }),
        ),
        (
            "13_spoken_expansion",
            20_000,
            Box::new(|| {
                black_box(sample_qty.to_spoken());
            }),
        ),
        (
            "14_inline_parse",
            2_000,
            Box::new(|| {
                black_box(inline_parse(black_box("Walked 5 km in 45 minutes.")).unwrap());
                black_box(
                    inline_parse_and_expand(black_box("Walked 5 km in 45 minutes.")).unwrap(),
                );
            }),
        ),
        (
            "15a_serialize_nested",
            20_000,
            Box::new(|| {
                black_box(sample_qty.to_json(true, true).unwrap());
            }),
        ),
        (
            "15b_deserialize_nested",
            20_000,
            Box::new(|| {
                black_box(Quantity::from_json(black_box(&sample_json)).unwrap());
            }),
        ),
    ];

    println!("WORKLOADS:");
    for (name, iters, f) in cases {
        let secs = measure_iters(iters, f);
        let us_per_op = (secs * 1e6) / (iters as f64);
        let ops_per_sec = (iters as f64) / secs;
        println!(
            "  {name}: iters={iters}, total={secs:.4}s, latency={us_per_op:.2} us, throughput={ops_per_sec:.1} ops/s"
        );
    }

    // 3. Batch scaling across 1, 100, 1_000, 10_000, 100_000, 1_000_000 texts
    println!("BATCH_SCALING:");
    for count in [1usize, 100, 1_000, 10_000, 100_000, 1_000_000] {
        let t0 = Instant::now();
        let mut total_q = 0usize;
        for i in 0..count {
            total_q += parser
                .parse(black_box(corpus[i % corpus.len()]))
                .unwrap()
                .len();
        }
        let elapsed = t0.elapsed().as_secs_f64();
        let tput = (count as f64) / elapsed;
        let us_per = (elapsed * 1e6) / (count as f64);
        println!(
            "  texts={count}: elapsed={elapsed:.4}s, us_per_text={us_per:.2}, throughput={tput:.1} texts/s, q={total_q}"
        );
    }

    // 4. Document length scaling (same sentence repeated cleanly)
    println!("DOC_LEN_SCALING:");
    for reps in [1usize, 10, 50, 200, 1_000] {
        let doc = "Sample mass 12.5 kg at 20 °C. ".repeat(reps);
        let iters = (5_000usize / reps).max(10);
        let secs = measure_iters(iters, || {
            black_box(parser.parse(black_box(&doc)).unwrap());
        });
        let ms_per = (secs * 1e3) / (iters as f64);
        let mb_s = ((doc.len() * iters) as f64) / (secs * 1024.0 * 1024.0);
        println!(
            "  bytes={}: reps={reps}, iters={iters}, ms_per_doc={ms_per:.3}, throughput={mb_s:.2} MiB/s",
            doc.len()
        );
    }

    // 5. Multithreaded scaling (1, 2, 4, 8 threads) on 10,000 total texts
    println!("THREAD_SCALING (40_000 texts total):");
    let total_work = 40_000usize;
    for threads in [1usize, 2, 4, 8] {
        let per_thread = total_work / threads;
        let t0 = Instant::now();
        thread::scope(|s| {
            for t in 0..threads {
                let p = Arc::clone(&parser);
                s.spawn(move || {
                    let mut sum = 0usize;
                    for i in 0..per_thread {
                        let idx = (t * per_thread + i) % corpus.len();
                        sum += p.parse(black_box(corpus[idx])).unwrap().len();
                    }
                    black_box(sum);
                });
            }
        });
        let elapsed = t0.elapsed().as_secs_f64();
        let tput = (total_work as f64) / elapsed;
        println!("  threads={threads}: total={elapsed:.4}s, throughput={tput:.1} texts/s");
    }
}
