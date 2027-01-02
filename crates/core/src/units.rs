//! One unit in another, inside search: `1km to mile`, `70 f in c`, `5 stóp na cm`.

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Length,
    Mass,
    Volume,
    Area,
    Speed,
    Time,
    Data,
    Heat,
    Energy,
    Power,
    Pressure,
}
use Kind::*;
struct Unit {
    kind: Kind,
    /// As it is written behind a number.
    sign: &'static str,
    /// How many of the first unit of its kind it is. For degrees see `heat`.
    is: f64,
    /// What it is called, in small letters.
    names: &'static str,
}
const fn unit(kind: Kind, sign: &'static str, is: f64, names: &'static str) -> Unit {
    Unit { kind, sign, is, names }
}
const UNITS: &[Unit] = &[
    unit(Length, "m", 1.0, "m meter meters metre metres metr metry metrów metrow metro metros mètre mètres метр метра метров"),
    unit(Length, "km", 1000.0, "km kms kilometer kilometers kilometre kilometres kilometr kilometry kilometrów kilometrow kilómetro kilómetros kilomètre kilomètres chilometro chilometri км"),
    unit(Length, "cm", 0.01, "cm centimeter centimeters centimetre centimetres centymetr centymetry centymetrów centymetrow zentimeter centímetro centímetros см"),
    unit(Length, "mm", 0.001, "mm millimeter millimeters millimetre millimetres milimetr milimetry milimetrów milimetrow мм"),
    unit(Length, "µm", 1e-6, "µm um micrometer micrometers micron microns mikrometr mikrometrów"),
    unit(Length, "nm", 1e-9, "nm nanometer nanometers nanometr nanometrów"),
    unit(Length, "mi", 1609.344, "mi mile miles mila mile mil meile meilen milla millas миля миль"),
    unit(Length, "yd", 0.9144, "yd yds yard yards jard jardy jardów jardow"),
    unit(Length, "ft", 0.3048, "ft foot feet ' stopa stopy stóp stop fuß pie pies"),
    unit(Length, "in", 0.0254, "in inch inches \" cal cale cali zoll pulgada pulgadas pouce pouces"),
    unit(Length, "nmi", 1852.0, "nmi nautical-mile nautical-miles"),
    unit(Length, "ly", 9.460_730_472_580_8e15, "ly lightyear lightyears light-year light-years"),
    unit(Mass, "kg", 1.0, "kg kgs kilogram kilograms kilo kilos kilogramy kilogramów kilogramow kilogramm кг"),
    unit(Mass, "g", 0.001, "g gram grams gramy gramów gramow gramm gramo gramos г"),
    unit(Mass, "mg", 1e-6, "mg milligram milligrams miligram miligramy miligramów"),
    unit(Mass, "t", 1000.0, "t ton tons tonne tonnes tona tony т"),
    unit(Mass, "lb", 0.453_592_37, "lb lbs pound pounds funt funty funtów funtow pfund libra libras livre livres"),
    unit(Mass, "oz", 0.028_349_523_125, "oz ounce ounces uncja uncje uncji unze unzen onza onzas"),
    unit(Mass, "st", 6.350_293_18, "st stone stones"),
    unit(Volume, "l", 1.0, "l liter liters litre litres litr litry litrów litrow litro litros л"),
    unit(Volume, "ml", 0.001, "ml milliliter milliliters millilitre millilitres mililitr mililitry mililitrów мл"),
    unit(Volume, "cl", 0.01, "cl centiliter centiliters centilitre centilitres"),
    unit(Volume, "m³", 1000.0, "m³ m3 cubic-meter cubic-meters cubic-metre cubic-metres"),
    unit(Volume, "cm³", 0.001, "cm³ cm3 cc"),
    unit(Volume, "gal", 3.785_411_784, "gal gallon gallons galon galony galonów galonow gallone gallonen galón galones"),
    unit(Volume, "qt", 0.946_352_946, "qt quart quarts kwarta kwarty"),
    unit(Volume, "pt", 0.473_176_473, "pt pint pints pinta pinty"),
    unit(Volume, "cups", 0.236_588_236_5, "cup cups tasse tassen taza tazas"),
    unit(Volume, "fl oz", 0.029_573_529_562_5, "floz fl-oz fluid-ounce fluid-ounces"),
    unit(Volume, "tbsp", 0.014_786_764_781_25, "tbsp tablespoon tablespoons"),
    unit(Volume, "tsp", 0.004_928_921_593_75, "tsp teaspoon teaspoons"),
    unit(Area, "m²", 1.0, "m² m2 sqm square-meter square-meters square-metre square-metres"),
    unit(Area, "km²", 1e6, "km² km2 sqkm square-kilometer square-kilometers square-kilometre square-kilometres"),
    unit(Area, "cm²", 1e-4, "cm² cm2 sqcm"),
    unit(Area, "ft²", 0.092_903_04, "ft² ft2 sqft square-foot square-feet"),
    unit(Area, "mi²", 2_589_988.110_336, "mi² mi2 sqmi square-mile square-miles"),
    unit(Area, "ha", 1e4, "ha hectare hectares hektar hektary hektarów hektarow"),
    unit(Area, "acres", 4_046.856_422_4, "acre acres akr akry akrów akrow"),
    unit(Speed, "km/h", 1.0 / 3.6, "km/h kmh kph kmph км/ч"),
    unit(Speed, "m/s", 1.0, "m/s mps м/с"),
    unit(Speed, "mph", 0.447_04, "mph mi/h"),
    unit(Speed, "kn", 1852.0 / 3600.0, "kn kt knot knots węzeł węzły węzłów"),
    unit(Speed, "ft/s", 0.3048, "ft/s fps"),
    unit(Time, "s", 1.0, "s sec secs second seconds sekunda sekundy sekund sekunden segundo segundos сек"),
    unit(Time, "ms", 0.001, "ms millisecond milliseconds milisekunda milisekundy milisekund"),
    unit(Time, "min", 60.0, "min mins minute minutes minuta minuty minut minuten minuto minutos мин"),
    unit(Time, "h", 3600.0, "h hr hrs hour hours godzina godziny godzin stunde stunden hora horas heure heures ч"),
    unit(Time, "days", 86_400.0, "d day days dzień dni tag tage día días jour jours"),
    unit(Time, "weeks", 604_800.0, "week weeks tydzień tygodnie tygodni woche wochen semana semanas semaine semaines"),
    unit(Time, "years", 31_556_952.0, "year years yr yrs rok lata lat jahr jahre año años an ans"),
    unit(Data, "B", 1.0, "byte bytes bajt bajty bajtów"),
    unit(Data, "kB", 1e3, "kb kilobyte kilobytes"),
    unit(Data, "MB", 1e6, "mb megabyte megabytes"),
    unit(Data, "GB", 1e9, "gb gigabyte gigabytes"),
    unit(Data, "TB", 1e12, "tb terabyte terabytes"),
    unit(Data, "PB", 1e15, "pb petabyte petabytes"),
    unit(Data, "KiB", 1024.0, "kib kibibyte kibibytes"),
    unit(Data, "MiB", 1_048_576.0, "mib mebibyte mebibytes"),
    unit(Data, "GiB", 1_073_741_824.0, "gib gibibyte gibibytes"),
    unit(Data, "TiB", 1_099_511_627_776.0, "tib tebibyte tebibytes"),
    unit(Data, "bit", 0.125, "bit bits bity bitów"),
    unit(Data, "kbit", 125.0, "kbit kbits kilobit kilobits"),
    unit(Data, "Mbit", 125e3, "mbit mbits megabit megabits"),
    unit(Data, "Gbit", 125e6, "gbit gbits gigabit gigabits"),
    unit(Heat, "°C", 1.0, "c °c celsius celsjusza celsjusz"),
    unit(Heat, "°F", 1.0, "f °f fahrenheit fahrenheita"),
    unit(Heat, "K", 1.0, "k kelvin kelvins kelwin kelwinów"),
    unit(Energy, "J", 1.0, "j joule joules dżul dżule dżuli"),
    unit(Energy, "kJ", 1e3, "kj kilojoule kilojoules"),
    unit(Energy, "kcal", 4184.0, "kcal kilocalorie kilocalories calories"),
    unit(Energy, "Wh", 3600.0, "wh"),
    unit(Energy, "kWh", 3.6e6, "kwh"),
    unit(Power, "W", 1.0, "w watt watts wat waty watów"),
    unit(Power, "kW", 1e3, "kw kilowatt kilowatts kilowat kilowaty kilowatów"),
    unit(Power, "hp", 745.699_871_582_270_2, "hp horsepower"),
    unit(Power, "PS", 735.498_75, "ps km-mechaniczny ch cv"),
    unit(Pressure, "Pa", 1.0, "pa pascal pascals"),
    unit(Pressure, "hPa", 100.0, "hpa mbar millibar"),
    unit(Pressure, "kPa", 1e3, "kpa"),
    unit(Pressure, "bar", 1e5, "bar bars"),
    unit(Pressure, "psi", 6_894.757_293_168, "psi"),
    unit(Pressure, "atm", 101_325.0, "atm atmosphere atmospheres atmosfera atmosfery atmosfer"),
    unit(Pressure, "mmHg", 133.322_387_415, "mmhg torr"),
];
/// What stands between two units.
const INTO: [&str; 20] = ["to", "in", "into", "as", "->", "→", "=", "=>", "na", "w", "do", "auf", "nach", "zu", "en", "a", "à", "em", "in’s", "в"];

fn of(name: &str) -> Option<&'static Unit> {
    let name = name.trim_end_matches('.');
    UNITS.iter().find(|u| u.names.split(' ').any(|n| n == name))
}
/// Words like `square meters` are one name.
fn named(words: &[&str]) -> Option<&'static Unit> {
    match words {
        [] => None,
        [one] => of(one),
        more => of(&more.join("-")),
    }
}
/// Degrees from and to Celsius.
fn heat(sign: &str, v: f64, back: bool) -> f64 {
    match (sign, back) {
        ("°F", false) => (v - 32.0) / 1.8,
        ("°F", true) => v * 1.8 + 32.0,
        ("K", false) => v - 273.15,
        ("K", true) => v + 273.15,
        _ => v,
    }
}
fn convert(v: f64, from: &Unit, to: &Unit) -> Option<f64> {
    if from.kind != to.kind {
        return None;
    }
    if from.kind == Heat {
        let c = heat(from.sign, v, false);
        return (c >= -273.15 - 1e-9).then(|| heat(to.sign, c, true));
    }
    Some(v * from.is / to.is)
}
/// As much of it as is of use: six figures, and never fewer than the whole number.
pub fn show(v: f64) -> String {
    if v == 0.0 || v.abs() >= 1e15 || v.abs() < 1e-6 {
        return if v == 0.0 { "0".into() } else { format!("{v:.5e}") };
    }
    let whole = v.abs().log10().floor() as i32 + 1;
    let s = format!("{v:.*}", (6 - whole).clamp(0, 11) as usize);
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// The result with its unit, and alone. `comma`: the user writes decimals with one.
pub fn answer(q: &str, comma: bool) -> Option<(String, String)> {
    let q = q.trim().trim_end_matches(['=', '?']).to_lowercase();
    let number = |c: char| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+') || c.is_whitespace();
    let end = q.find(|c| !number(c))?;
    let (n, rest) = q.split_at(end);
    let n: String = n.split_whitespace().collect();
    // `5,000` is five thousand for some, and five for others.
    let n = if comma { n.replace(',', ".") } else if n.split(',').skip(1).all(|g| g.split('.').next().is_some_and(|g| g.len() == 3)) { n.replace(',', "") } else { n.replace(',', ".") };
    let v: f64 = n.parse().ok()?;
    let words: Vec<&str> = rest.split_whitespace().collect();
    let found = (1..words.len()).find_map(|i| {
        // `5 in in cm`: the word between them, if there is one, is no unit there.
        let from = named(&words[..i])?;
        let to = if INTO.contains(&words[i]) { named(&words[i + 1..]) } else { None };
        let to = to.or_else(|| named(&words[i..]))?;
        convert(v, from, to).map(|x| (x, to))
    });
    let (x, to) = found?;
    let n = show(x);
    Some((format!("{n} {}", to.sign), n))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn say(q: &str) -> String {
        answer(q, false).map(|a| a.0).unwrap_or_default()
    }
    #[test]
    fn one_unit_in_another() {
        for (q, want) in [
            ("1km to mile", "0.621371 mi"), ("1 km to miles", "0.621371 mi"), ("5 ft in cm", "152.4 cm"), ("12 in in cm", "30.48 cm"), ("12 in cm", "30.48 cm"),
            ("10 lbs to kg", "4.53592 kg"), ("100 f to c", "37.7778 °C"), ("20°C in F", "68 °F"), ("0 k to c", "-273.15 °C"), ("-40 c to f", "-40 °F"),
            ("2 gallons to liters", "7.57082 l"), ("100 km/h to mph", "62.1371 mph"), ("1 gb to mb", "1000 MB"), ("1 gib to mib", "1024 MiB"), ("5,000 m to km", "5 km"),
            ("90 min to h", "1.5 h"), ("3 stopy na cm", "91.44 cm"), ("1 mile = km", "1.60934 km"), ("10 square meters to square feet", "107.639 ft²"), ("1 hp to w", "745.7 W"),
            ("2 bar to psi", "29.0075 psi"), ("1000000 mm to km", "1 km"),
        ] {
            assert_eq!(say(q), want, "{q}");
        }
        assert_eq!(answer("1,5 km na m", true).unwrap(), ("1500 m".into(), "1500".into()));
    }
    #[test]
    fn what_is_no_such_question_has_no_answer() {
        for q in ["1km to kg", "km to mile", "7 zip", "10 km", "3 d", "2 in 1", "1 km to", "office 365 in word", "-300 c to f", "", "5"] {
            assert_eq!(say(q), "", "{q}");
        }
    }
    #[test]
    fn a_name_means_one_unit_only() {
        let mut seen = std::collections::HashMap::new();
        for u in UNITS {
            for n in u.names.split(' ') {
                if let Some(other) = seen.insert(n, u.sign) {
                    assert_eq!(other, u.sign, "{n}");
                }
            }
        }
    }
}
