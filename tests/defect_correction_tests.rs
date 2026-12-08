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
