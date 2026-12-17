use std::hint::black_box;
use std::sync::Arc;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use quantulum_rs::{
    Quantity, QuantulumParser, Registry, RegistryBuilder, UnitConverter, convert_value,
    inline_parse, inline_parse_and_expand, parse,
};

fn build_shared_corpus() -> Vec<&'static str> {
    vec![
        "The cable is 12.5 km long.",
        "twenty six million and seventy two hundred metres",
        "Cruising at 450 km/h with 45 N·m torque and 5.5 kg/cm³.",
        "Between 5 and 10 mm at 12.5 +/- 0.25 °C (-8 to -2 °C).",
        "Capacitor rated at 12.5 F while oven operates at 350 F.",
        "α-quartz wafer 100 µm at ΔT = 5.0 °C (Москва), 5.5×10⁻³ N/mm².",
        "Total profit reached $4.2B after ($120) fee and 19% withholding.",
        "Battery capacity 65 Wh, weight 1.35 kg, screen 15.6 inches.",
        "Flow rate 18.5 L/min at 16 bar and 2.45 GHz RF power 150 mW.",
        "Meet at 5 pm in Chennai near Room 42A12 without any units.",
    ]
}

fn bench_workloads(c: &mut Criterion) {
    let parser = QuantulumParser::new().expect("default parser builds");

    // 1. Default registry initialization
    c.bench_function("01_default_registry_init", |b| {
        b.iter(|| black_box(Registry::default_en_us().unwrap()))
    });

    // 2. Shared registry retrieval
    let _ = Registry::shared_en_us().unwrap();
    c.bench_function("02_shared_registry_get", |b| {
        b.iter(|| black_box(Registry::shared_en_us().unwrap()))
    });

    // 3. Configurable parser construction
    c.bench_function("03_parser_construction", |b| {
        b.iter(|| black_box(QuantulumParser::new().unwrap()))
    });

    // 4. Simple unambiguous quantity extraction
    c.bench_function("04_simple_unambiguous", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse(black_box("The cable is 12.5 km long."))
                    .unwrap(),
            )
        })
    });

    // 5. Spelled-out number extraction
    c.bench_function("05_spelled_out", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse(black_box(
                        "two and one-half metres plus three hundred fifty grams",
                    ))
                    .unwrap(),
            )
        })
    });

    // 6. Compound unit extraction
    c.bench_function("06_compound_units", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse(black_box("Speed 450 km/h, torque 45 N·m, flux 20 Wh/m²."))
                    .unwrap(),
            )
        })
    });

    // 7. Ranges and uncertainties
    c.bench_function("07_ranges_and_uncertainties", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse(black_box(
                        "Between 5 and 10 mm with 12.5 +/- 0.25 kg and -8 to -2 °C.",
                    ))
                    .unwrap(),
            )
        })
    });

    // 8. Ambiguous contextual measurements
    c.bench_function("08_ambiguous_contextual", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse(black_box(
                        "Capacitor rated at 12.5 F while oven operates at 350 F.",
                    ))
                    .unwrap(),
            )
        })
    });

    // 9. Long documents (~4.5 KB)
    let long_doc = "Laser wavelength 532 nm, pulse energy 1.2 mJ, pressure 150 kPa. ".repeat(75);
    c.bench_function("09_long_document_4_5kb", |b| {
        b.iter(|| black_box(parser.parse(black_box(&long_doc)).unwrap()))
    });

    // 10. Multiple quantities in single document (25 quantities)
    let multi_doc = "5 kg, 12.5 km/h, 350 F, $4.2B, 250 ml, ".repeat(5);
    c.bench_function("10_multi_quantity_25x", |b| {
        b.iter(|| black_box(parser.parse(black_box(&multi_doc)).unwrap()))
    });

    // 11. Unicode-heavy text
    let unicode_doc =
        "α-quartz wafer width 100 µm at ΔT = 5.0 °C (Москва), 5.5×10⁻³ N/mm² and 2⁴ Ω.";
    c.bench_function("11_unicode_heavy", |b| {
        b.iter(|| black_box(parser.parse(black_box(unicode_doc)).unwrap()))
    });

    // 12. Custom registry parsing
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
    c.bench_function("12_custom_registry_parse", |b| {
        b.iter(|| {
            black_box(
                custom_parser
                    .parse(black_box("The Harvard Bridge is 364.4 smoots long."))
                    .unwrap(),
            )
        })
    });

    // 13. Spoken quantity expansion
    let sample_qty = parse("12.5 km")
        .unwrap()
        .into_iter()
        .next()
        .expect("one quantity");
    c.bench_function("13_spoken_expansion", |b| {
        b.iter(|| black_box(sample_qty.to_spoken()))
    });

    // 14. Inline parsing
    c.bench_function("14a_inline_parse", |b| {
        b.iter(|| black_box(inline_parse(black_box("Walked 5 km in 45 minutes.")).unwrap()))
    });
    c.bench_function("14b_inline_parse_and_expand", |b| {
        b.iter(|| {
            black_box(inline_parse_and_expand(black_box("Walked 5 km in 45 minutes.")).unwrap())
        })
    });

    // 15. Serialization and deserialization
    let sample_json = sample_qty.to_json(true, true).unwrap();
    c.bench_function("15a_serialize_json_nested", |b| {
        b.iter(|| black_box(sample_qty.to_json(true, true).unwrap()))
    });
    c.bench_function("15b_serialize_json_simplified", |b| {
        b.iter(|| black_box(sample_qty.to_json(false, false).unwrap()))
    });
    c.bench_function("15c_deserialize_json", |b| {
        b.iter(|| black_box(Quantity::from_json(black_box(&sample_json)).unwrap()))
    });

    // 16. Opt-in metadata parsing comparison
    c.bench_function("16a_parse_with_metadata_simple", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse_with_metadata(black_box("The cable is 12.5 km long."))
                    .unwrap(),
            )
        })
    });
    c.bench_function("16b_parse_with_metadata_ranges", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse_with_metadata(black_box(
                        "Between 10 and 15 kg, or 5 +/- 0.2 kg and 10 to 20 m.",
                    ))
                    .unwrap(),
            )
        })
    });
    c.bench_function("16c_parse_with_metadata_multi_25x", |b| {
        b.iter(|| black_box(parser.parse_with_metadata(black_box(&multi_doc)).unwrap()))
    });

    // 17. Default vs strict compound-delimiter parsing
    let strict_parser = QuantulumParser::builder()
        .strict_compound_delimiters(true)
        .build()
        .unwrap();
    let strict_sample = "1 PayPal, a gin, 10km, 100kWh, 9.8 m/s², 0.25 W/(m*K), 10 N m, 10 N*m";
    c.bench_function("17a_default_compound_and_words", |b| {
        b.iter(|| black_box(parser.parse(black_box(strict_sample)).unwrap()))
    });
    c.bench_function("17b_strict_compound_and_words", |b| {
        b.iter(|| black_box(strict_parser.parse(black_box(strict_sample)).unwrap()))
    });

    // 18. Default vs preference-enabled ambiguous parsing
    let mut bench_prefs = quantulum_rs::UnitPreferences::new();
    bench_prefs
        .prefer_for_surface("\"", &["second of arc", "inch"])
        .unwrap();
    bench_prefs
        .prefer_for_surface("F", &["farad", "degree fahrenheit"])
        .unwrap();
    let pref_parser = QuantulumParser::builder()
        .unit_preferences(bench_prefs)
        .build()
        .unwrap();
    let ambig_sample = "The board is 24\" and capacitor is 12.5 F while oven is 350 F.";
    c.bench_function("18a_default_ambiguous_prefs", |b| {
        b.iter(|| black_box(parser.parse(black_box(ambig_sample)).unwrap()))
    });
    c.bench_function("18b_preference_enabled_ambiguous", |b| {
        b.iter(|| black_box(pref_parser.parse(black_box(ambig_sample)).unwrap()))
    });

    // Stage 19: ISO currency code prefix vs symbol currency prefix
    c.bench_function("19a_iso_currency_prefix", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse(black_box("Invoice total: USD 100 and EUR 50.25."))
                    .unwrap(),
            )
        })
    });
    c.bench_function("19b_symbol_currency_prefix", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse(black_box("Invoice total: $100 and €50.25."))
                    .unwrap(),
            )
        })
    });

    // Stage 20: Grouped and nested compound unit expressions
    c.bench_function("20a_grouped_compound", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse(black_box("Torque rate 10 (N*m)/s and 10 (m/s)^2."))
                    .unwrap(),
            )
        })
    });
    c.bench_function("20b_nested_compound", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse(black_box("Pressure 5 kg/(m*(s^2)) and 5 kg/(m/s)."))
                    .unwrap(),
            )
        })
    });
    c.bench_function("20c_grouped_metadata", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse_with_metadata(black_box("Pressure 5 kg/(m*(s^2)) and 10 (N*m)/s."))
                    .unwrap(),
            )
        })
    });
    c.bench_function("20d_grouped_strict", |b| {
        b.iter(|| {
            black_box(
                strict_parser
                    .parse(black_box("5 kg/(m*(s^2)) and 10 (N*m)/s."))
                    .unwrap(),
            )
        })
    });

    // Stage 21: Registry prefix macros & significant digits
    let macro_units_json = r#"{"widget":{"entity":"length","URI":"Widget","surfaces":["widget"],"symbols":["wdg"],"prefixes":["all_SI","all_binary"]}}"#;
    c.bench_function("21a_registry_macro_build", |b| {
        b.iter(|| {
            black_box(
                RegistryBuilder::new("en_US")
                    .with_custom_units_json(black_box(macro_units_json))
                    .build()
                    .unwrap(),
            )
        })
    });
    c.bench_function("21b_significant_digits_extract", |b| {
        b.iter(|| {
            let aqs = parser
                .parse_with_metadata(black_box("Sample 1.200 m, 0.00450 kg, 1.20e3 s, 1200.0 K"))
                .unwrap();
            let sum: usize = aqs
                .iter()
                .filter_map(|aq| aq.source_metadata.significant_digits())
                .sum();
            black_box(sum)
        })
    });

    c.bench_function("26_parse_structured_no_contextual", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse_structured(black_box("The cable is 12.5 km long."))
                    .unwrap(),
            )
        })
    });
    c.bench_function("26_parse_structured_bare_units", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse_structured(black_box(
                        "Mass measured in kilograms and speed expressed in metres per second.",
                    ))
                    .unwrap(),
            )
        })
    });
    c.bench_function("26_parse_structured_preceding_units", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse_structured(black_box("Recorded on day 5, week 3, month 6, year 2."))
                    .unwrap(),
            )
        })
    });
    c.bench_function("26_parse_structured_counted_entities", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse_structured(black_box("Inventory: 50 cars, 12 books, 200 people."))
                    .unwrap(),
            )
        })
    });
    c.bench_function("26_fractional_exponent", |b| {
        b.iter(|| black_box(parser.parse(black_box("5 m^0.5")).unwrap()))
    });
    c.bench_function("26_fractional_grouped", |b| {
        b.iter(|| black_box(parser.parse(black_box("10 (m/s)^(1/2)")).unwrap()))
    });

    // Stage 27.2 conversion benchmarks
    c.bench_function("27_2_convert_linear", |b| {
        b.iter(|| {
            black_box(
                parser
                    .convert_value(black_box(2.5), black_box("mile"), black_box("kilometre"))
                    .unwrap(),
            )
        })
    });
    c.bench_function("27_2_convert_compound", |b| {
        b.iter(|| {
            black_box(
                parser
                    .convert_value(
                        black_box(72.0),
                        black_box("kilometre/hour"),
                        black_box("metre/second"),
                    )
                    .unwrap(),
            )
        })
    });
    c.bench_function("27_2_convert_temp", |b| {
        b.iter(|| {
            black_box(
                parser
                    .convert_value(
                        black_box(25.0),
                        black_box("degree Celsius"),
                        black_box("degree fahrenheit"),
                    )
                    .unwrap(),
            )
        })
    });
    c.bench_function("27_2_convert_fractional", |b| {
        b.iter(|| {
            black_box(
                parser
                    .convert_value(
                        black_box(1.0),
                        black_box("centimetre^(1/2)"),
                        black_box("metre^(1/2)"),
                    )
                    .unwrap(),
            )
        })
    });
    c.bench_function("27_2_convert_cold_compound", |b| {
        let reg = Arc::clone(parser.registry());
        b.iter(|| {
            let conv = UnitConverter::new(Arc::clone(&reg));
            black_box(
                conv.convert_value(
                    black_box(72.0),
                    black_box("kilometre/hour"),
                    black_box("metre/second"),
                )
                .unwrap(),
            )
        })
    });
    c.bench_function("27_2_convert_batch_100", |b| {
        b.iter(|| {
            let mut sum = 0.0_f64;
            for i in 0..100 {
                sum += convert_value(black_box(i as f64), "kilometre", "metre").unwrap();
            }
            black_box(sum)
        })
    });
    c.bench_function("27_3_ambiguous_parse", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse(black_box(
                        "The oven operates at 350 F, near the 10 F capacitor.",
                    ))
                    .unwrap(),
            )
        })
    });
    c.bench_function("27_3_diagnostics_parse", |b| {
        b.iter(|| {
            black_box(
                parser
                    .parse_with_diagnostics(black_box(
                        "The oven operates at 350 F, near the 10 F capacitor.",
                    ))
                    .unwrap(),
            )
        })
    });

    // Batch scaling via Criterion (100 and 1,000 texts cycling 10-text shared corpus)
    let corpus = build_shared_corpus();
    let mut group = c.benchmark_group("batch_parse");
    for count in [100usize, 1_000] {
        group.throughput(Throughput::Elements(count as u64));
        group.bench_function(format!("{count}_texts"), |b| {
            b.iter(|| {
                let mut total = 0usize;
                for i in 0..count {
                    let s = corpus[i % corpus.len()];
                    total += parser.parse(black_box(s)).unwrap().len();
                }
                black_box(total)
            })
        });
    }
    group.bench_function("100_texts_with_metadata", |b| {
        b.iter(|| {
            let mut total = 0usize;
            for i in 0..100 {
                let s = corpus[i % corpus.len()];
                total += parser.parse_with_metadata(black_box(s)).unwrap().len();
            }
            black_box(total)
        })
    });
    group.finish();

    // Stage 28.2: Spanish (es_ES) workloads
    let es_parser = QuantulumParser::with_language("es_ES").expect("es_ES parser builds");
    c.bench_function("28_2_es_parser_construction", |b| {
        b.iter(|| black_box(QuantulumParser::with_language("es_ES").unwrap()))
    });
    c.bench_function("28_2_es_numeric", |b| {
        b.iter(|| {
            black_box(
                es_parser
                    .parse(black_box("El puente mide 1.234,56 metros."))
                    .unwrap(),
            )
        })
    });
    c.bench_function("28_2_es_spellout", |b| {
        b.iter(|| {
            black_box(
                es_parser
                    .parse(black_box("Recaudaron dos millones de euros."))
                    .unwrap(),
            )
        })
    });
    c.bench_function("28_2_es_compound", |b| {
        b.iter(|| {
            black_box(
                es_parser
                    .parse(black_box("El tren circula a 90 kilómetros por hora."))
                    .unwrap(),
            )
        })
    });
    c.bench_function("28_2_es_structured", |b| {
        b.iter(|| {
            black_box(
                es_parser
                    .parse_structured(black_box(
                        "Masa (kg). Vendieron 50 coches eléctricos. La caja mide 16 por 18 centímetros.",
                    ))
                    .unwrap(),
            )
        })
    });
    let es_corpus = [
        "La distancia es de 12,5 kilómetros.",
        "El tren circula a 90 kilómetros por hora.",
        "La temperatura está entre 15 y 25 grados Celsius.",
        "El condensador tiene 12,5 F.",
        "El presupuesto es de 1.234,56 euros.",
    ];
    c.bench_function("28_2_es_batch_100", |b| {
        b.iter(|| {
            let mut total = 0usize;
            for i in 0..100 {
                let s = es_corpus[i % es_corpus.len()];
                total += es_parser.parse(black_box(s)).unwrap().len();
            }
            black_box(total)
        })
    });

    // Stage 28.3: Russian (ru_RU) workloads
    let ru_parser = QuantulumParser::with_language("ru_RU").expect("ru_RU parser builds");
    c.bench_function("28_3_ru_parser_construction", |b| {
        b.iter(|| black_box(QuantulumParser::with_language("ru_RU").unwrap()))
    });
    c.bench_function("28_3_ru_numeric", |b| {
        b.iter(|| {
            black_box(
                ru_parser
                    .parse(black_box("Высота башни 1 234,56 м."))
                    .unwrap(),
            )
        })
    });
    c.bench_function("28_3_ru_spellout", |b| {
        b.iter(|| {
            black_box(
                ru_parser
                    .parse(black_box("Инвестировали два миллиона рублей."))
                    .unwrap(),
            )
        })
    });
    c.bench_function("28_3_ru_compound", |b| {
        b.iter(|| {
            black_box(
                ru_parser
                    .parse(black_box(
                        "Поезд движется со скоростью 90 километров в час.",
                    ))
                    .unwrap(),
            )
        })
    });
    c.bench_function("28_3_ru_structured", |b| {
        b.iter(|| {
            black_box(
                ru_parser
                    .parse_structured(black_box(
                        "Масса (кг). Выпустили 50 электрических автомобилей. Коробка 16 на 18 сантиметров.",
                    ))
                    .unwrap(),
            )
        })
    });
    let ru_corpus = [
        "Масса посылки составляет 12,5 кг.",
        "Поезд движется со скоростью 90 километров в час.",
        "Расстояние от 10 до 20 метров.",
        "Напряжение в сети 220 В.",
        "Бюджет проекта 1 234,56 рублей.",
    ];
    c.bench_function("28_3_ru_batch_100", |b| {
        b.iter(|| {
            let mut total = 0usize;
            for i in 0..100 {
                let s = ru_corpus[i % ru_corpus.len()];
                total += ru_parser.parse(black_box(s)).unwrap().len();
            }
            black_box(total)
        })
    });
}

criterion_group!(benches, bench_workloads);
criterion_main!(benches);
