#![no_main]

use std::sync::LazyLock;

use libfuzzer_sys::fuzz_target;
use quantulum_rs::{QuantulumParser, UnitPreferences, parse, parse_with_metadata, slice_char_span};

static PREF_PARSER: LazyLock<QuantulumParser> = LazyLock::new(|| {
    let mut prefs = UnitPreferences::new();
    let _ = prefs.prefer_for_surface("\"", &["second of arc", "inch"]);
    let _ = prefs.prefer_for_surface("F", &["farad", "degree fahrenheit"]);
    QuantulumParser::builder()
        .unit_preferences(prefs)
        .build()
        .expect("valid pref parser")
});

static AGG_PARSER: LazyLock<QuantulumParser> = LazyLock::new(|| {
    QuantulumParser::builder()
        .aggregate_compounds(true)
        .build()
        .expect("valid agg parser")
});

fuzz_target!(|data: &str| {
    if data.len() > 8192 {
        return;
    }
    if let Ok(qs) = parse(data) {
        let char_len = data.chars().count();
        let mut prev_end = 0usize;
        for q in &qs {
            assert!(q.value.is_finite(), "non-finite value: {:?}", q.value);
            if let Some(u) = q.uncertainty {
                assert!(u.is_finite(), "non-finite uncertainty: {:?}", u);
            }
            if let Some((s, e)) = q.span {
                assert!(
                    s <= e && e <= char_len,
                    "invalid span ({s}, {e}) for len {char_len}"
                );
                assert!(
                    s >= prev_end,
                    "overlapping spans: prev_end={prev_end}, next_start={s}"
                );
                prev_end = e;
                let sliced = slice_char_span(data, (s, e)).expect("valid UTF-8 char span slice");
                assert_eq!(q.surface.as_deref(), Some(sliced));
            }
        }
        let qs2 = parse(data).expect("deterministic re-parse");
        assert_eq!(qs, qs2);

        let pqs = PREF_PARSER.parse(data).expect("pref parser parse");
        assert_eq!(pqs.len(), qs.len());
        for q in &pqs {
            assert!(q.value.is_finite());
            if let Some((s, e)) = q.span {
                let _ = slice_char_span(data, (s, e)).expect("valid pref span");
            }
        }

        let aqs = parse_with_metadata(data).expect("parse_with_metadata must match parse");
        assert_eq!(aqs.len(), qs.len());
        for (aq, q) in aqs.iter().zip(&qs) {
            assert_eq!(&aq.quantity, q);
            if let Some((ns, ne)) = aq.numeric_span() {
                assert!(ns <= ne && ne <= char_len);
                let sliced = slice_char_span(data, (ns, ne)).expect("valid numeric_span slice");
                assert_eq!(aq.numeric_surface(), Some(sliced));
            }
            if let Some((us, ue)) = aq.unit_span() {
                assert!(us <= ue && ue <= char_len);
                let sliced = slice_char_span(data, (us, ue)).expect("valid unit_span slice");
                assert_eq!(aq.raw_unit(), Some(sliced));
            }
            let meta = aq.source_metadata();
            assert_eq!(meta.numeric_spans.len(), meta.numeric_surfaces.len());
            for (&sp, surf) in meta.numeric_spans.iter().zip(&meta.numeric_surfaces) {
                assert!(sp.0 <= sp.1 && sp.1 <= char_len);
                assert_eq!(slice_char_span(data, sp).expect("valid num comp"), surf);
            }
            assert_eq!(meta.unit_spans.len(), meta.raw_units.len());
            for (&sp, surf) in meta.unit_spans.iter().zip(&meta.raw_units) {
                assert!(sp.0 <= sp.1 && sp.1 <= char_len);
                assert_eq!(slice_char_span(data, sp).expect("valid unit comp"), surf);
            }
            if let Some(sd) = meta.significant_digits() {
                assert!(sd >= 1 && meta.numeric_spans.is_empty());
            }
        }

        let agg_qs = AGG_PARSER
            .parse_with_metadata(data)
            .expect("agg parser parse_with_metadata");
        let mut agg_prev_end = 0usize;
        for aq in &agg_qs {
            assert!(aq.quantity.value.is_finite());
            if let Some((s, e)) = aq.quantity.span {
                assert!(s <= e && e <= char_len && s >= agg_prev_end);
                agg_prev_end = e;
                assert_eq!(
                    aq.quantity.surface.as_deref(),
                    Some(slice_char_span(data, (s, e)).expect("agg span"))
                );
            }
            let meta = aq.source_metadata();
            assert_eq!(meta.numeric_spans.len(), meta.numeric_surfaces.len());
            for (&sp, surf) in meta.numeric_spans.iter().zip(&meta.numeric_surfaces) {
                assert!(sp.0 <= sp.1 && sp.1 <= char_len);
                assert_eq!(slice_char_span(data, sp).expect("agg num comp"), surf);
            }
            assert_eq!(meta.unit_spans.len(), meta.raw_units.len());
            for (&sp, surf) in meta.unit_spans.iter().zip(&meta.raw_units) {
                assert!(sp.0 <= sp.1 && sp.1 <= char_len);
                assert_eq!(slice_char_span(data, sp).expect("agg unit comp"), surf);
            }
        }
    }
});
