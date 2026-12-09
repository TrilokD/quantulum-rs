//! Regression tests for intentional Stage 2 corrections of confirmed `quantulum3 0.11.0` defects.

use quantulum_rs::{extract_numeric_candidates, parse};

#[test]
fn audit_01_textual_uncertainty_plus_or_minus() {
    // Upstream 0.11.0 splits "5 plus or minus 0.5 kg" into [5.0, 0.5] due to unescaped
    // whitespace in re.VERBOSE. Rust parses it as a single value-with-uncertainty candidate.
    let text = "5 plus or minus 0.5 kg";
    let cands = extract_numeric_candidates(text);
    assert_eq!(cands.len(), 1);
    assert!((cands[0].value - 5.0).abs() < 1e-12);
    assert_eq!(cands[0].uncertainty, Some(0.5));
    assert_eq!(cands[0].surface, "5 plus or minus 0.5");
    assert_eq!(cands[0].span, (0, 19));

    let text2 = "10 plus minus 2 m";
    let cands2 = extract_numeric_candidates(text2);
    assert_eq!(cands2.len(), 1);
    assert!((cands2[0].value - 10.0).abs() < 1e-12);
    assert_eq!(cands2[0].uncertainty, Some(2.0));
}

#[test]
fn audit_02_superscript_exponent_normalization() {
    // Upstream 0.11.0 discards exp.replace(superscript, substitute) in resolve_exponents.
    let cands = extract_numeric_candidates("2⁴");
    assert_eq!(cands.len(), 1);
    assert!((cands[0].value - 16.0).abs() < 1e-12);
    assert_eq!(cands[0].surface, "2⁴");
    assert_eq!(cands[0].span, (0, 2));

    let cands2 = extract_numeric_candidates("5.5x10⁻³");
    assert_eq!(cands2.len(), 1);
    assert!((cands2[0].value - 0.0055).abs() < 1e-12);
    assert_eq!(cands2[0].surface, "5.5x10⁻³");
}

#[test]
fn gh_87_standalone_exponentials_without_breaking_identifiers_or_units() {
    // Upstream 0.11.0 parses "10^6" as [10.0, 6.0].
    let cands = extract_numeric_candidates("10^6");
    assert_eq!(cands.len(), 1);
    assert!((cands[0].value - 1_000_000.0).abs() < 1e-6);
    assert_eq!(cands[0].surface, "10^6");
    assert_eq!(cands[0].span, (0, 4));

    // Must not misinterpret unit powers like "5 m^2" or identifiers like "var^2"
    let unit_pow = extract_numeric_candidates("5 m^2");
    assert_eq!(unit_pow.len(), 2); // 5 and 2 (unit "m^2" is not turned into 10^6)
    assert!((unit_pow[0].value - 5.0).abs() < 1e-12);

    let ident_pow = extract_numeric_candidates("var^2");
    assert_eq!(ident_pow.len(), 1);
    assert!((ident_pow[0].value - 2.0).abs() < 1e-12);
    assert_eq!(ident_pow[0].surface, "2");
}

#[test]
fn gh_40_mixed_number_one_and_one_half() {
    // Upstream 0.11.0 returns [(0.5, "one-half meters")] dropping "one and".
    let text = "one and one-half meters";
    let cands = extract_numeric_candidates(text);
    assert_eq!(cands.len(), 1);
    assert!((cands[0].value - 1.5).abs() < 1e-12);
    assert_eq!(cands[0].surface, "one and one-half");
    assert_eq!(cands[0].span, (0, 16));
}

#[test]
fn stage_6_1_a1_trailing_common_word_at_not_absorbed_as_ampere_turn() {
    // Confirmed upstream 0.11.0 defect: "450 km/h at altitude 10 km for 2 hours."
    // absorbs trailing "at" as "kilometre per hour per ampere-turn".
    let res = parse("450 km/h at altitude 10 km for 2 hours.").unwrap();
    assert_eq!(res.len(), 3);
    assert_eq!(res[0].surface.as_deref(), Some("450 km/h"));
    assert_eq!(res[0].unit.name, "kilometre per hour");
    assert_eq!(res[0].unit.entity.name, "speed");
    assert_eq!(res[1].surface.as_deref(), Some("10 km"));
    assert_eq!(res[2].surface.as_deref(), Some("2 hours"));

    // Legitimate ampere-turn measurements remain supported.
    let res_coil = parse("The coil has 5 at.").unwrap();
    assert_eq!(res_coil.len(), 1);
    assert_eq!(res_coil[0].surface.as_deref(), Some("5 at"));
    assert_eq!(res_coil[0].unit.name, "ampere-turn");
    assert_eq!(res_coil[0].unit.entity.name, "magnetomotive force");

    let res_at = parse("5 At magnetomotive force").unwrap();
    assert_eq!(res_at.len(), 1);
    assert_eq!(res_at[0].surface.as_deref(), Some("5 At"));
    assert_eq!(res_at[0].unit.name, "ampere-turn");
    assert_eq!(res_at[0].unit.entity.name, "magnetomotive force");
}

#[test]
fn stage_6_1_a2_time_expression_filtering_after_pruning() {
    // Confirmed upstream 0.11.0 defect: "5 pm in Chennai" prunes "in" then leaves
    // "5 pm" as picometre instead of filtering it like standalone "5 pm".
    assert!(parse("5 pm in Chennai").unwrap().is_empty());
    assert!(parse("5 pm").unwrap().is_empty());

    // Legitimate units beginning with time-like prefixes or common words remain supported.
    let mins = parse("5 minutes").unwrap();
    assert_eq!(mins.len(), 1);
    assert_eq!(mins[0].unit.name, "minute");

    let inches = parse("5 inches").unwrap();
    assert_eq!(inches.len(), 1);
    assert_eq!(inches[0].unit.name, "inch");

    let hours = parse("5 hours").unwrap();
    assert_eq!(hours.len(), 1);
    assert_eq!(hours[0].unit.name, "hour");
}

#[test]
fn stage_6_1_a3_watt_hour_energy_entity_resolution() {
    // Confirmed upstream 0.11.0 limitation: Wh / MWh / watt hours had entity "unknown"
    // because entities.json defines energy = force * length, power = energy / time,
    // without an explicit power * time entry.
    for (input, expected_unit) in [
        ("65 Wh", "watt hour"),
        ("500 kWh", "kilowatt hour"),
        ("20 MWh", "megawatt hour"),
        ("100 watt hours", "watt hour"),
    ] {
        let res = parse(input).unwrap();
        assert_eq!(res.len(), 1, "input: {input}");
        assert_eq!(res[0].unit.name, expected_unit, "input: {input}");
        assert_eq!(res[0].unit.entity.name, "energy", "input: {input}");
    }

    // Radiant exposure (Wh/m^2) must remain distinct from both energy and irradiance (W/m^2).
    let rad = parse("5 Wh/m²").unwrap();
    assert_eq!(rad.len(), 1);
    assert_eq!(rad[0].unit.name, "watt hour per square metre");
    assert_eq!(rad[0].unit.entity.name, "unknown");
    assert_ne!(rad[0].unit.entity.name, "energy");
    assert_ne!(rad[0].unit.entity.name, "irradiance");
}

#[test]
fn stage_7_a1_ampere_followed_by_at_generalized() {
    // Uppercase " A " must not be misparsed as the division operator " a ".
    let motor = parse("Motor draws 17.0 A at startup.").unwrap();
    assert_eq!(motor.len(), 1);
    assert_eq!(motor[0].surface.as_deref(), Some("17.0 A"));
    assert!((motor[0].value - 17.0).abs() < 1e-12);
    assert_eq!(motor[0].unit.name, "ampere");
    assert_eq!(motor[0].unit.entity.name, "current");

    let alt = parse("450 km/h at altitude").unwrap();
    assert_eq!(alt.len(), 1);
    assert_eq!(alt[0].surface.as_deref(), Some("450 km/h"));
    assert_eq!(alt[0].unit.name, "kilometre per hour");

    // Legitimate ampere-turn measurements remain preserved.
    let coil = parse("The coil has 5 at.").unwrap();
    assert_eq!(coil.len(), 1);
    assert_eq!(coil[0].unit.name, "ampere-turn");

    let force = parse("5 At magnetomotive force").unwrap();
    assert_eq!(force.len(), 1);
    assert_eq!(force[0].unit.name, "ampere-turn");

    // Upstream spellout substitution expands standalone "a" -> "1" before unit scan.
    let rate = parse("5 dollars a day").unwrap();
    assert_eq!(rate.len(), 2);
    assert_eq!(rate[0].unit.name, "dollar");
    assert_eq!(rate[1].unit.name, "day");
}

#[test]
fn stage_7_a2_farad_vs_fahrenheit_lexical_disambiguation() {
    for input in ["Capacitor rated at 12.5 F.", "The capacitance is 5 F."] {
        let res = parse(input).unwrap();
        assert_eq!(res.len(), 1, "input: {input}");
        assert_eq!(res[0].unit.name, "farad", "input: {input}");
        assert_eq!(res[0].unit.entity.name, "capacitance", "input: {input}");
    }

    for input in ["The temperature is 100 F.", "The oven operates at 350 F."] {
        let res = parse(input).unwrap();
        assert_eq!(res.len(), 1, "input: {input}");
        assert_eq!(res[0].unit.name, "degree fahrenheit", "input: {input}");
        assert_eq!(res[0].unit.entity.name, "temperature", "input: {input}");
    }
}

#[test]
fn stage_7_2_currency_parens_suffix_12hr_time_and_underscore_ident() {
    // Parenthesized magnitude currency: ($42.5M) -> -42_500_000 dollar
    let fin =
        parse("Operating profit climbed to $1.85B while restructuring cost ($42.5M).").unwrap();
    assert_eq!(fin.len(), 2);
    assert!((fin[0].value - 1.85e9).abs() < 1e-3);
    assert!((fin[1].value - (-42.5e6)).abs() < 1e-3);
    assert_eq!(fin[1].surface.as_deref(), Some("($42.5M)"));
    assert_eq!(fin[1].unit.name, "dollar");
    assert_eq!(fin[1].unit.entity.name, "currency");

    // 10..12 am/pm filtered as clock times, while >12 pm remains picometre
    assert!(
        parse("Flight boarding closes at 11 pm local time.")
            .unwrap()
            .is_empty()
    );
    assert!(parse("10 am").unwrap().is_empty());
    assert!(parse("12 pm").unwrap().is_empty());
    let pm25 = parse("25 pm").unwrap();
    assert_eq!(pm25.len(), 1);
    assert_eq!(pm25[0].unit.name, "picometre");

    // Underscore identifier boundary: x86_64 must not extract 64
    assert!(
        parse("Deploy kernel x86_64 patches during off-peak hours.")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn stage_8_a_quantities_json_parser_defect_fixes() {
    // 1. "six weeks'" -> preserves trailing genitive span/surface like upstream get_surface()
    let r1 = parse("six weeks'").unwrap();
    assert_eq!(r1.len(), 1);
    assert!((r1[0].value - 6.0).abs() < 1e-12);
    assert_eq!(r1[0].unit.name, "week");
    assert_eq!(r1[0].surface.as_deref(), Some("six weeks'"));
    assert_eq!(r1[0].span, Some((0, 10)));

    // 2. "four times per week" -> "times" is unit "count", not multiplication op at idx==0
    let r2 = parse("four times per week").unwrap();
    assert_eq!(r2.len(), 1);
    assert!((r2[0].value - 4.0).abs() < 1e-12);
    assert_eq!(r2[0].unit.name, "count per week");
    assert_eq!(r2[0].unit.entity.name, "instance frequency");
    assert_eq!(r2[0].surface.as_deref(), Some("four times per week"));
    assert_eq!(r2[0].span, Some((0, 19)));

    // 3. "8x2^10 bits" -> arbitrary integer base in scientific/exponent notation
    let r3 = parse("8x2^10 bits").unwrap();
    assert_eq!(r3.len(), 1);
    assert!((r3[0].value - 8192.0).abs() < 1e-12);
    assert_eq!(r3[0].unit.name, "bit");
    assert_eq!(r3[0].surface.as_deref(), Some("8x2^10 bits"));
    assert_eq!(r3[0].span, Some((0, 11)));

    // 4. "10 000 dollars" -> space-separated thousands grouping
    let r4 = parse("10 000 dollars").unwrap();
    assert_eq!(r4.len(), 1);
    assert!((r4[0].value - 10_000.0).abs() < 1e-12);
    assert_eq!(r4[0].unit.name, "dollar");
    assert_eq!(r4[0].surface.as_deref(), Some("10 000 dollars"));
    assert_eq!(r4[0].span, Some((0, 14)));

    // 5. "a ⅓ cup" -> "a" is not substituted as "1" before Unicode fraction
    let r5 = parse("a ⅓ cup").unwrap();
    assert_eq!(r5.len(), 1);
    assert!((r5[0].value - (1.0 / 3.0)).abs() < 1e-12);
    assert_eq!(r5[0].unit.name, "cup");
    assert_eq!(r5[0].surface.as_deref(), Some("⅓ cup"));
    assert_eq!(r5[0].span, Some((2, 7)));

    // 6. "three million, two hundred & forty" -> comma-attached scale + "&"
    let r6 = parse("three million, two hundred & forty").unwrap();
    assert_eq!(r6.len(), 1);
    assert!((r6[0].value - 3_000_240.0).abs() < 1e-12);
    assert_eq!(r6[0].unit.name, "dimensionless");
    assert_eq!(
        r6[0].surface.as_deref(),
        Some("three million, two hundred & forty")
    );
    assert_eq!(r6[0].span, Some((0, 34)));
}

fn assert_span_surface_invariant(input: &str, quantities: &[quantulum_rs::Quantity]) {
    let mut prev_end = 0usize;
    for q in quantities {
        let (s, e) = q.span.expect("quantity must have span");
        assert!(
            s >= prev_end,
            "overlapping spans in {input:?}: prev_end={prev_end}, next_start={s}"
        );
        assert!(s <= e, "inverted span in {input:?}: ({s}, {e})");
        let sliced: String = input.chars().skip(s).take(e - s).collect();
        assert_eq!(
            q.surface.as_deref(),
            Some(sliced.as_str()),
            "span slice mismatch for {input:?} at ({s}, {e})"
        );
        prev_end = e;
    }
}

#[test]
fn stage_11_b1_issue_8_magnitude_propagation_in_ranges() {
    for (input, exp_val, exp_unc, exp_surf, exp_span) in [
        (
            "1 to 2 million dollars",
            1_500_000.0,
            500_000.0,
            "1 to 2 million dollars",
            (0, 22),
        ),
        (
            "$1 to $2 million",
            1_500_000.0,
            500_000.0,
            "$1 to $2 million",
            (0, 16),
        ),
        (
            "between 1 and 2 million dollars",
            1_500_000.0,
            500_000.0,
            "between 1 and 2 million dollars",
            (0, 31),
        ),
        (
            "1–2 billion dollars",
            1_500_000_000.0,
            500_000_000.0,
            "1–2 billion dollars",
            (0, 19),
        ),
    ] {
        let res = parse(input).unwrap();
        assert_eq!(res.len(), 1, "input: {input}");
        assert!((res[0].value - exp_val).abs() < 1e-6, "input: {input}");
        assert_eq!(res[0].uncertainty, Some(exp_unc), "input: {input}");
        assert_eq!(res[0].unit.name, "dollar", "input: {input}");
        assert_eq!(res[0].unit.entity.name, "currency", "input: {input}");
        assert_eq!(res[0].surface.as_deref(), Some(exp_surf), "input: {input}");
        assert_eq!(res[0].span, Some(exp_span), "input: {input}");
        assert_span_surface_invariant(input, &res);
    }

    // Explicitly scaled LHS must NOT be multiplied again by RHS scale
    let scaled = parse("500 thousand to 2 million dollars").unwrap();
    assert_eq!(scaled.len(), 1);
    assert!((scaled[0].value - 1_250_000.0).abs() < 1e-6);
    assert_eq!(scaled[0].uncertainty, Some(750_000.0));
    assert_span_surface_invariant("500 thousand to 2 million dollars", &scaled);

    // Ordinary unscaled and negative ranges stay untouched
    let neg = parse("-5 to -2 °C").unwrap();
    assert_eq!(neg.len(), 1);
    assert!((neg[0].value - (-3.5)).abs() < 1e-12);
    assert_eq!(neg[0].uncertainty, Some(1.5));
    assert_span_surface_invariant("-5 to -2 °C", &neg);

    let plain = parse("1 to 2 dollars").unwrap();
    assert_eq!(plain.len(), 1);
    assert!((plain[0].value - 1.5).abs() < 1e-12);
    assert_eq!(plain[0].uncertainty, Some(0.5));
    assert_span_surface_invariant("1 to 2 dollars", &plain);

    // Additional scale & scientific notation protection boundaries
    let hund = parse("1.5 to 2.5 hundred dollars").unwrap();
    assert_eq!(hund.len(), 1);
    assert!((hund[0].value - 200.0).abs() < 1e-6);
    assert_eq!(hund[0].uncertainty, Some(50.0));
    assert_span_surface_invariant("1.5 to 2.5 hundred dollars", &hund);

    let thou = parse("1 to 2 thousand dollars").unwrap();
    assert_eq!(thou.len(), 1);
    assert!((thou[0].value - 1_500.0).abs() < 1e-6);
    assert_span_surface_invariant("1 to 2 thousand dollars", &thou);

    let tril = parse("1 to 2 trillion dollars").unwrap();
    assert_eq!(tril.len(), 1);
    assert!((tril[0].value - 1.5e12).abs() < 1.0);
    assert_span_surface_invariant("1 to 2 trillion dollars", &tril);

    let sci = parse("1e-3 to 2 million dollars").unwrap();
    assert_eq!(sci.len(), 1);
    assert!((sci[0].value - 1_000_000.000_5).abs() < 1e-6);
    assert_span_surface_invariant("1e-3 to 2 million dollars", &sci);

    let sci_u = parse("1.5×10^-3 to 2 million dollars").unwrap();
    assert_eq!(sci_u.len(), 1);
    assert!((sci_u[0].value - 1_000_000.000_75).abs() < 1e-6);
    assert_span_surface_invariant("1.5×10^-3 to 2 million dollars", &sci_u);
}

#[test]
fn stage_11_b2_issue_6_parenthesized_compound_denominators() {
    let r1 = parse("0.25 W/(m*k)").unwrap();
    assert_eq!(r1.len(), 1);
    assert!((r1[0].value - 0.25).abs() < 1e-12);
    assert_eq!(r1[0].unit.name, "watt per metre per kelvin");
    assert_eq!(r1[0].unit.entity.name, "thermal conductivity");
    assert_eq!(r1[0].surface.as_deref(), Some("0.25 W/(m*k)"));
    assert_eq!(r1[0].span, Some((0, 12)));
    assert_span_surface_invariant("0.25 W/(m*k)", &r1);

    let r2 = parse("10 W/(m K)").unwrap();
    assert_eq!(r2.len(), 1);
    assert!((r2[0].value - 10.0).abs() < 1e-12);
    assert_eq!(r2[0].unit.name, "watt per metre per kelvin");
    assert_eq!(r2[0].unit.entity.name, "thermal conductivity");
    assert_eq!(r2[0].surface.as_deref(), Some("10 W/(m K)"));
    assert_eq!(r2[0].span, Some((0, 10)));
    assert_span_surface_invariant("10 W/(m K)", &r2);

    let r3 = parse("5 kg/(m*s^2)").unwrap();
    assert_eq!(r3.len(), 1);
    assert!((r3[0].value - 5.0).abs() < 1e-12);
    assert_eq!(r3[0].unit.name, "kilogram per metre per square second");
    assert_eq!(
        r3[0].unit.entity.name,
        parse("5 kg/m/s^2").unwrap()[0].unit.entity.name
    );
    assert_eq!(r3[0].surface.as_deref(), Some("5 kg/(m*s^2)"));
    assert_eq!(r3[0].span, Some((0, 12)));
    assert_span_surface_invariant("5 kg/(m*s^2)", &r3);

    // Spaces inside parens, multi-measurement, and unparenthesized preservation
    let r_ws = parse("0.25 W/( m*k )").unwrap();
    assert_eq!(r_ws.len(), 1);
    assert_eq!(r_ws[0].unit.name, "watt per metre per kelvin");
    assert_span_surface_invariant("0.25 W/( m*k )", &r_ws);

    let multi = parse("0.25 W/(m*k) + 10 W/(m K)").unwrap();
    assert_eq!(multi.len(), 2);
    assert_span_surface_invariant("0.25 W/(m*k) + 10 W/(m K)", &multi);

    // Preserve unparenthesized semantics: 10 W/m K keeps existing sticky denominator behavior
    let unparen = parse("10 W/m K").unwrap();
    assert_eq!(unparen.len(), 1);
    assert_eq!(unparen[0].unit.name, "watt per metre per kelvin");
    assert_span_surface_invariant("10 W/m K", &unparen);

    // Exceeding MAX_COMPOUND_UNITS (1 + 4 = 5) inside parens rolls back denominator cleanly
    let over_limit = parse("5 kg/(m*s*K*A)").unwrap();
    assert_eq!(over_limit.len(), 1);
    assert_eq!(over_limit[0].unit.name, "kilogram");
    assert_eq!(over_limit[0].surface.as_deref(), Some("5 kg"));
    assert_span_surface_invariant("5 kg/(m*s*K*A)", &over_limit);

    // Malformed, unmatched, empty, or nested parentheses must roll back safely
    for bad in [
        "0.25 W/(",
        "0.25 W/()",
        "0.25 W/((m*k))",
        "0.25 W/(m*k",
        "0.25 W/(xyz)",
        "0.25 W/(m*k)x",
    ] {
        let res = parse(bad).unwrap();
        assert_eq!(res.len(), 1, "bad input: {bad}");
        assert_eq!(res[0].unit.name, "watt", "bad input: {bad}");
        assert_eq!(
            res[0].surface.as_deref(),
            Some("0.25 W"),
            "bad input: {bad}"
        );
        assert_span_surface_invariant(bad, &res);
    }
}

#[test]
fn stage_11_b3_issue_126_repeated_unit_ranges() {
    for (input, exp_val, exp_unc, exp_unit, exp_surf, exp_span) in [
        ("2in-100in", 51.0, 49.0, "inch", "2in-100in", (0, 9)),
        (
            "2 in - 100 in",
            51.0,
            49.0,
            "inch",
            "2 in - 100 in",
            (0, 13),
        ),
        (
            "2 inches to 100 inches",
            51.0,
            49.0,
            "inch",
            "2 inches to 100 inches",
            (0, 22),
        ),
        ("10 kg–20 kg", 15.0, 5.0, "kilogram", "10 kg–20 kg", (0, 11)),
    ] {
        let res = parse(input).unwrap();
        assert_eq!(res.len(), 1, "input: {input}");
        assert!((res[0].value - exp_val).abs() < 1e-12, "input: {input}");
        assert_eq!(res[0].uncertainty, Some(exp_unc), "input: {input}");
        assert_eq!(res[0].unit.name, exp_unit, "input: {input}");
        assert_eq!(res[0].surface.as_deref(), Some(exp_surf), "input: {input}");
        assert_eq!(res[0].span, Some(exp_span), "input: {input}");
        assert_span_surface_invariant(input, &res);
    }

    // Incompatible units must NOT be reconciled into a single range
    let incomp = parse("10 kg - 20 m").unwrap();
    assert_eq!(incomp.len(), 2);
    assert_eq!(incomp[0].unit.name, "kilogram");
    assert_eq!(incomp[1].unit.name, "metre");
    assert_span_surface_invariant("10 kg - 20 m", &incomp);
}

#[test]
fn stage_11_b4_issue_135_idiomatic_once_upon_a_time() {
    assert!(parse("Once upon a time, she arrived.").unwrap().is_empty());
    assert!(parse("once upon a time").unwrap().is_empty());

    // Legitimate count & frequency expressions remain supported
    let freq = parse("four times per week").unwrap();
    assert_eq!(freq.len(), 1);
    assert_eq!(freq[0].unit.name, "count per week");
    assert_span_surface_invariant("four times per week", &freq);

    let rep = parse("She called 3 times.").unwrap();
    assert_eq!(rep.len(), 1);
    assert!((rep[0].value - 3.0).abs() < 1e-12);
    assert_eq!(rep[0].unit.name, "count");
    assert_span_surface_invariant("She called 3 times.", &rep);

    let one = parse("one time").unwrap();
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].unit.name, "count");
    assert_span_surface_invariant("one time", &one);
}

#[test]
fn fuzz_parse_overlapping_prefix_currency_regression() {
    for input in ["1 $.1 tm$2  o", "1 $.1", "1 $ .1"] {
        let res = parse(input).unwrap();
        assert_span_surface_invariant(input, &res);
    }
}
