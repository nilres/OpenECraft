use super::voltage;

#[test]
fn a_voltage_is_taken_only_without_doubt() {
    for (text, volts, kind) in [("24 V", "24", ""), ("24VDC", "24", "DC"), ("230 V AC", "230", "AC"), ("DC 24,5 V", "24.5", "DC"), ("24 V AC/DC", "24", "AC/DC")] {
        assert_eq!(voltage(text), Some((volts.to_string(), kind)), "{text}");
    }
    for text in ["", "24", "24-48 V", "24 V AC/DC 50/60Hz", "AC 24 V DC", "V"] {
        assert_eq!(voltage(text), None, "{text}");
    }
}
