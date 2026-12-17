#![no_main]

use std::sync::LazyLock;

use libfuzzer_sys::fuzz_target;
use quantulum_rs::{
    MAX_GEOMETRIC_AXES, QuantulumParser, parse_structured_for_language, parse_with_language,
    parse_with_metadata_for_language, slice_char_span,
};

static AGG_ES_PARSER: LazyLock<QuantulumParser> = LazyLock::new(|| {
    QuantulumParser::builder()
        .language("es_ES")
        .aggregate_compounds(true)
        .build()
        .expect("valid es_ES agg parser")
});

fuzz_target!(|data: &str| {
    if data.len() > 8192 {
        return;
    }
    if let Ok(qs) = parse_with_language(data, "es_ES") {
        let char_len = data.chars().count();
        let mut prev_end = 0usize;
        for q in &qs {
            assert_eq!(q.lang, "es_ES");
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
                let sliced = slice_char_span(data, (s, e)).expect("valid UTF-8 char span");
                assert_eq!(q.surface.as_deref(), Some(sliced));
            }
        }
        let qs2 = parse_with_language(data, "es_ES").expect("deterministic re-parse");
        assert_eq!(qs, qs2);

        let aqs = parse_with_metadata_for_language(data, "es_ES")
            .expect("parse_with_metadata_for_language");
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
                let _ = slice_char_span(data, (us, ue)).expect("valid unit_span slice");
            }
        }

        let agg_qs = AGG_ES_PARSER
            .parse_with_metadata(data)
            .expect("agg_es_parser");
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
        }

        let st = parse_structured_for_language(data, "es_ES").expect("parse_structured es_ES");
        assert_eq!(st.quantities, aqs);
        for vq in &st.vague_quantities {
            assert!(vq.span.0 <= vq.span.1 && vq.span.1 <= char_len);
            assert_eq!(
                slice_char_span(data, vq.span).expect("vague span"),
                vq.surface
            );
        }
        for gd in &st.geometric_dimensions {
            assert!(gd.axes.len() >= 2 && gd.axes.len() <= MAX_GEOMETRIC_AXES);
            assert!(gd.span.0 <= gd.span.1 && gd.span.1 <= char_len);
            assert_eq!(
                slice_char_span(data, gd.span).expect("geom span"),
                gd.surface
            );
        }
        for bu in &st.bare_units {
            assert!(bu.span.0 <= bu.span.1 && bu.span.1 <= char_len);
            assert_eq!(
                slice_char_span(data, bu.span).expect("bare span"),
                bu.surface
            );
        }
        for pu in &st.preceding_units {
            assert!(pu.index.is_finite());
            assert!(pu.span.0 <= pu.span.1 && pu.span.1 <= char_len);
            assert_eq!(
                slice_char_span(data, pu.span).expect("preceding span"),
                pu.surface
            );
        }
        for ce in &st.counted_entities {
            assert!(ce.value.is_finite());
            assert!(ce.span.0 <= ce.span.1 && ce.span.1 <= char_len);
            assert_eq!(
                slice_char_span(data, ce.span).expect("counted span"),
                ce.surface
            );
        }
    }
});
