//! Fabric `fabric.mod.json` bağımlılık denetimi.
//!
//! Sürüm yüklemi (predicate) anlamı Fabric Loader ile aynıdır:
//! `=`, `>=`, `>`, `<=`, `<`, `~` (aynı minor), `^` (aynı major), `*`,
//! `x`/`X`/`*` joker bileşenleri (`0.5.x`), dize içinde boşlukla VE,
//! dizi olarak VEYA. Ön sürüm (`-beta`) aynı çekirdekli sürümden küçüktür;
//! `+build` karşılaştırmada yok sayılır. Semver olmayan sürümler yalnızca
//! tam eşitlikle eşleşir.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::io::{Cursor, Read};

use crate::McError;

/// Semver çekirdeği + ön sürüm. `pre: Some(vec![])` sondaki `-` demektir
/// (her ön sürümden küçük).
#[derive(Debug, Clone)]
struct Sem {
    core: Vec<u64>,
    pre: Option<Vec<String>>,
}

fn parse(v: &str) -> Option<Sem> {
    let v = v.split('+').next()?;
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (v, None),
    };
    let core = core
        .split('.')
        .map(|p| if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) { p.parse().ok() } else { None })
        .collect::<Option<Vec<u64>>>()?;
    let pre = pre.map(|p| if p.is_empty() { vec![] } else { p.split('.').map(str::to_string).collect() });
    Some(Sem { core, pre })
}

fn cmp_ident(a: &str, b: &str) -> Ordering {
    match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => a.cmp(b),
    }
}

fn cmp_sem(a: &Sem, b: &Sem) -> Ordering {
    let n = a.core.len().max(b.core.len());
    let get = |c: &[u64], i: usize| c.get(i).copied().unwrap_or(0);
    let core = (0..n).map(|i| get(&a.core, i).cmp(&get(&b.core, i))).find(|o| o.is_ne());
    if let Some(o) = core {
        return o;
    }
    match (&a.pre, &b.pre) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => x
            .iter()
            .zip(y)
            .map(|(p, q)| cmp_ident(p, q))
            .find(|o| o.is_ne())
            .unwrap_or_else(|| x.len().cmp(&y.len())),
    }
}

/// `idx` bileşenini bir artırır, sonrasını atar; en küçük ön sürüm (`X.Y-`).
fn bump(p: &Sem, idx: usize) -> Sem {
    let mut core = p.core.clone();
    core.resize(idx + 1, 0);
    core[idx] += 1;
    Sem { core, pre: Some(vec![]) }
}

fn is_wild(c: &str) -> bool {
    matches!(c, "x" | "X" | "*")
}

fn single(version: &str, pred: &str) -> bool {
    if pred == "*" {
        return true;
    }
    let (op, rest) = [">=", "<=", ">", "<", "=", "~", "^"]
        .iter()
        .find_map(|op| pred.strip_prefix(op).map(|r| (*op, r)))
        .unwrap_or(("", pred));
    if rest.split('.').any(is_wild) {
        let Some(v) = parse(version) else { return false };
        let prefix: Option<Vec<u64>> =
            rest.split('.').take_while(|c| !is_wild(c)).map(|c| c.parse().ok()).collect();
        let Some(prefix) = prefix else { return false };
        return prefix.iter().enumerate().all(|(i, p)| v.core.get(i).copied().unwrap_or(0) == *p);
    }
    let (Some(v), Some(p)) = (parse(version), parse(rest)) else {
        return matches!(op, "" | "=") && version == rest;
    };
    let c = cmp_sem(&v, &p);
    match op {
        "" | "=" => c.is_eq(),
        ">=" => c.is_ge(),
        ">" => c.is_gt(),
        "<=" => c.is_le(),
        "<" => c.is_lt(),
        "~" => c.is_ge() && cmp_sem(&v, &bump(&p, 1)).is_lt(),
        "^" => c.is_ge() && cmp_sem(&v, &bump(&p, 0)).is_lt(),
        _ => false,
    }
}

fn cmp_version(a: &str, b: &str) -> Ordering {
    match (parse(a), parse(b)) {
        (Some(x), Some(y)) => cmp_sem(&x, &y),
        _ => Ordering::Equal,
    }
}

/// Bir jar içindeki tek bir mod (üst düzey ya da iç içe).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModMeta {
    pub id: String,
    pub version: String,
    pub provides: Vec<String>,
    pub depends: Vec<(String, Vec<String>)>,
    pub breaks: Vec<(String, Vec<String>)>,
}

/// Karşılanmayan bir `depends` ya da tetiklenen bir `breaks`.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    /// Sorunlu modu (depends/breaks sahibini) içeren jar'ın anahtarı (Modrinth project_id).
    pub owner: String,
    /// `dep` kimliğini sağlayan jar'ın anahtarı; `minecraft`/`fabricloader` için `None`.
    pub target: Option<String>,
    /// true: `breaks` tetiklendi; false: `depends` karşılanmadı.
    pub breaks: bool,
    pub mod_id: String,
    pub dep: String,
    pub range: String,
    pub selected: String,
}

/// `version`, `pred` yüklemini sağlıyor mu (boşlukla ayrılmış parçalar VE).
pub fn matches(version: &str, pred: &str) -> bool {
    pred.split_whitespace().all(|p| single(version, p))
}

/// Sorunları çözmek için o sürümden çıkarılacak adaylar.
/// `brought`: jar anahtarı -> o jar'ı getiren aday slug'ları; `core`: çıkarılamaz adaylar.
/// `depends` sorununda önce bağımlı (owner), `breaks` sorununda önce bozulan
/// taraf (target) çıkarılır; o taraf zorunlu bir adaya dokunuyorsa öbür taraf
/// denenir. İki taraf da zorunluysa hata döner.
pub fn to_drop(
    problems: &[Problem],
    brought: &HashMap<String, Vec<String>>,
    core: &[&str],
) -> Result<std::collections::BTreeSet<String>, String> {
    let side = |key: Option<&String>| -> Option<Vec<String>> {
        let slugs = brought.get(key?)?;
        (!slugs.is_empty() && !slugs.iter().any(|s| core.contains(&s.as_str()))).then(|| slugs.clone())
    };
    let mut out = std::collections::BTreeSet::new();
    for p in problems {
        let (first, second) =
            if p.breaks { (p.target.as_ref(), Some(&p.owner)) } else { (Some(&p.owner), p.target.as_ref()) };
        let slugs = side(first).or_else(|| side(second)).ok_or_else(|| {
            format!("{} -> {} {} ({}): iki taraf da zorunlu aday", p.mod_id, p.dep, p.range, p.selected)
        })?;
        out.extend(slugs);
    }
    Ok(out)
}

/// Dizi yüklemi: herhangi biri sağlanırsa true.
pub fn matches_any(version: &str, preds: &[String]) -> bool {
    preds.iter().any(|p| matches(version, p))
}

/// Jar baytlarından üst düzey mod (ilk eleman) ve iç içe modlar.
pub fn read_jar(bytes: &[u8]) -> Result<Vec<ModMeta>, McError> {
    let mut out = Vec::new();
    collect(bytes, 0, &mut out)?;
    if out.is_empty() {
        return Err(McError::Invalid("fabric.mod.json missing in jar".into()));
    }
    Ok(out)
}

fn invalid(e: impl std::fmt::Display) -> McError {
    McError::Invalid(format!("could not read jar: {e}"))
}

fn preds(v: &serde_json::Value) -> Vec<String> {
    match v {
        serde_json::Value::String(s) => vec![s.clone()],
        serde_json::Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        _ => vec![],
    }
}

fn dep_map(v: Option<&serde_json::Value>) -> Vec<(String, Vec<String>)> {
    v.and_then(|v| v.as_object())
        .map(|o| o.iter().map(|(k, v)| (k.clone(), preds(v))).collect())
        .unwrap_or_default()
}

fn collect(bytes: &[u8], depth: usize, out: &mut Vec<ModMeta>) -> Result<(), McError> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(invalid)?;
    let mut raw = Vec::new();
    match z.by_name("fabric.mod.json") {
        Ok(mut f) => f.read_to_end(&mut raw).map_err(invalid)?,
        Err(zip::result::ZipError::FileNotFound) => return Ok(()),
        Err(e) => return Err(invalid(e)),
    };
    let text = String::from_utf8_lossy(&raw);
    let j: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| McError::Invalid(format!("could not read fabric.mod.json: {e}")))?;
    let id = j["id"].as_str().ok_or_else(|| McError::Invalid("no id in fabric.mod.json".into()))?;
    out.push(ModMeta {
        id: id.to_string(),
        version: j["version"].as_str().unwrap_or_default().to_string(),
        provides: preds(&j["provides"]),
        depends: dep_map(j.get("depends")),
        breaks: dep_map(j.get("breaks")),
    });
    if depth >= 4 {
        return Ok(());
    }
    let nested: Vec<String> = j["jars"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x["file"].as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    for name in nested {
        let mut buf = Vec::new();
        match z.by_name(&name) {
            Ok(mut f) => f.read_to_end(&mut buf).map_err(invalid)?,
            Err(zip::result::ZipError::FileNotFound) => continue,
            Err(e) => return Err(invalid(e)),
        };
        collect(&buf, depth + 1, out)?;
    }
    Ok(())
}

/// Bir Minecraft sürümü için seçilen jar'ları denetler.
/// `jars`: (anahtar, `read_jar` sonucu). Yalnızca seçilen kümede olan
/// bağımlılıklar ile `minecraft` ve `fabricloader` denetlenir.
/// Fabric gibi: üst düzey modlar her zaman yüklenir; bir kimliği üst düzey
/// sağlamıyorsa iç içe sağlayıcılardan en yenisi seçilir. Yalnızca seçilen
/// (yüklenecek) modların `depends`/`breaks` alanları denetlenir.
pub fn check(mc: &str, loader: &str, jars: &[(String, Vec<ModMeta>)]) -> Vec<Problem> {
    // kimlik -> (sürüm, jar indeksi, mod indeksi)
    let mut eff: HashMap<&str, (&str, usize, usize)> = HashMap::new();
    for (ji, (_, mods)) in jars.iter().enumerate() {
        if let Some(top) = mods.first() {
            for id in std::iter::once(&top.id).chain(&top.provides) {
                eff.entry(id.as_str()).or_insert((top.version.as_str(), ji, 0));
            }
        }
    }
    let tops: Vec<&str> = eff.keys().copied().collect();
    for (ji, (_, mods)) in jars.iter().enumerate() {
        for (mi, m) in mods.iter().enumerate().skip(1) {
            for id in std::iter::once(&m.id).chain(&m.provides) {
                if tops.contains(&id.as_str()) {
                    continue;
                }
                let e = eff.entry(id.as_str()).or_insert((m.version.as_str(), ji, mi));
                if cmp_version(&m.version, e.0).is_gt() {
                    *e = (m.version.as_str(), ji, mi);
                }
            }
        }
    }
    // (seçilen sürüm, sağlayan jar anahtarı)
    let selected = |id: &str| -> Option<(&str, Option<String>)> {
        match id {
            "minecraft" => Some((mc, None)),
            "fabricloader" => Some((loader, None)),
            _ => eff.get(id).map(|e| (e.0, Some(jars[e.1].0.clone()))),
        }
    };
    let mut out = Vec::new();
    for (ji, (key, mods)) in jars.iter().enumerate() {
        for (mi, m) in mods.iter().enumerate() {
            if eff.get(m.id.as_str()).map(|e| (e.1, e.2)) != Some((ji, mi)) {
                continue;
            }
            let problem = |dep: &str, range: String, sel: &str, target: Option<String>, breaks: bool| Problem {
                owner: key.clone(),
                target,
                breaks,
                mod_id: m.id.clone(),
                dep: dep.to_string(),
                range,
                selected: sel.to_string(),
            };
            for (dep, ps) in &m.depends {
                if *dep == m.id {
                    continue;
                }
                if let Some((v, t)) = selected(dep) {
                    if !matches_any(v, ps) {
                        out.push(problem(dep, ps.join(" || "), v, t, false));
                    }
                }
            }
            for (dep, ps) in &m.breaks {
                if let Some((v, t)) = selected(dep) {
                    if matches_any(v, ps) {
                        out.push(problem(dep, format!("breaks {}", ps.join(" || ")), v, t, true));
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn m(v: &str, p: &str) -> bool {
        matches(v, p)
    }

    #[test]
    fn exact_star_and_build_metadata() {
        assert!(m("1.2.3", "*"));
        assert!(m("anything", "*"));
        assert!(m("1.2.3", "1.2.3"));
        assert!(m("1.2.3", "=1.2.3"));
        assert!(!m("1.2.4", "1.2.3"));
        assert!(m("0.5.13+mc1.20.1", "0.5.13"));
        assert!(m("1.21", "1.21.0"));
        assert!(m("26.1", ">=26.1.0"));
    }

    #[test]
    fn comparison_operators() {
        assert!(m("0.16.0", ">=0.15.0"));
        assert!(m("0.15.0", ">=0.15.0"));
        assert!(!m("0.14.9", ">=0.15.0"));
        assert!(m("0.15.1", ">0.15.0"));
        assert!(!m("0.15.0", ">0.15.0"));
        assert!(m("1.20.1", "<=1.20.1"));
        assert!(!m("1.20.2", "<=1.20.1"));
        assert!(m("1.20.1", "<1.20.2"));
        assert!(!m("1.20.2", "<1.20.2"));
        assert!(m("1.10.0", ">1.9.0"), "sayısal, sözlüksel değil");
    }

    #[test]
    fn tilde_is_same_minor() {
        assert!(m("1.2.3", "~1.2.3"));
        assert!(m("1.2.9", "~1.2.3"));
        assert!(!m("1.2.2", "~1.2.3"));
        assert!(!m("1.3.0", "~1.2.3"));
        assert!(!m("1.3.0-beta.1", "~1.2.3"));
    }

    #[test]
    fn caret_is_same_major() {
        assert!(m("1.9.0", "^1.2.3"));
        assert!(!m("1.2.2", "^1.2.3"));
        assert!(!m("2.0.0", "^1.2.3"));
        assert!(!m("2.0.0-alpha", "^1.2.3"));
        assert!(m("0.9.0", "^0.5.0"), "Fabric'te ^ sıfır major'da da aynı major demek");
    }

    #[test]
    fn x_wildcards() {
        assert!(m("0.5.13+mc1.20.1", "0.5.x"));
        assert!(m("0.5.0-beta.1", "0.5.x"));
        assert!(!m("0.6.0", "0.5.x"));
        assert!(!m("0.4.9", "0.5.x"));
        assert!(m("1.20.4", "1.20.X"));
        assert!(m("1.7.0", "1.x"));
        assert!(m("1.7.0", "1.*"));
        assert!(!m("2.0.0", "1.x"));
    }

    #[test]
    fn space_is_and_array_is_or() {
        assert!(m("0.4.5", ">=0.4.0 <0.5"));
        assert!(!m("0.5.0", ">=0.4.0 <0.5"));
        assert!(!m("0.3.9", ">=0.4.0 <0.5"));
        let arr = vec!["0.5.9".to_string(), "0.5.11".to_string()];
        assert!(!matches_any("0.5.8+mc1.20.6", &arr));
        assert!(matches_any("0.5.11+mc1.20.6", &arr));
    }

    #[test]
    fn prerelease_is_lower_than_release() {
        assert!(m("1.0.0-beta", "<1.0.0"));
        assert!(!m("1.0.0-beta", ">=1.0.0"));
        assert!(m("1.20.1", ">=1.20-"));
        assert!(m("1.20-pre1", ">=1.20-"));
        assert!(m("1.0.0-alpha.10", ">1.0.0-alpha.2"), "sayısal tanımlayıcı sayısal karşılaştırılır");
        assert!(m("1.0.0-alpha.1", ">1.0.0-alpha"), "daha uzun ön sürüm büyüktür");
        assert!(m("1.0.0-beta", ">1.0.0-alpha.9"));
        assert!(m("1.0.0-alpha", ">1.0.0-9"), "sayısal tanımlayıcı alfasayısaldan küçüktür");
    }

    #[test]
    fn non_semver_only_equals() {
        assert!(m("v3.10.2", "v3.10.2"));
        assert!(!m("v3.10.2", ">=1.0.0"));
        assert!(!m("1.0.0", ">=v1"));
    }

    fn meta(id: &str, version: &str, depends: &[(&str, &[&str])], breaks: &[(&str, &[&str])]) -> ModMeta {
        let conv = |x: &[(&str, &[&str])]| {
            x.iter().map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect())).collect()
        };
        ModMeta { id: id.into(), version: version.into(), provides: vec![], depends: conv(depends), breaks: conv(breaks) }
    }

    fn jar(key: &str, mods: Vec<ModMeta>) -> (String, Vec<ModMeta>) {
        (key.to_string(), mods)
    }

    #[test]
    fn check_reports_unsatisfied_selected_dependency() {
        let jars = vec![
            jar("SOD", vec![meta("sodium", "0.5.8+mc1.20.6", &[], &[])]),
            jar("IRIS", vec![meta("iris", "1.7.2", &[("sodium", &["0.5.9", "0.5.11"]), ("missing-lib", &[">=9"])], &[])]),
        ];
        let p = check("1.20.5", "0.20.1", &jars);
        assert_eq!(
            p,
            vec![Problem {
                owner: "IRIS".into(),
                target: Some("SOD".into()),
                breaks: false,
                mod_id: "iris".into(),
                dep: "sodium".into(),
                range: "0.5.9 || 0.5.11".into(),
                selected: "0.5.8+mc1.20.6".into(),
            }]
        );
    }

    #[test]
    fn check_minecraft_and_loader() {
        let jars = vec![jar(
            "A",
            vec![meta("a", "1.0.0", &[("minecraft", &["~1.20.4"]), ("fabricloader", &[">=0.21.0"]), ("java", &[">=99"])], &[])],
        )];
        let p = check("1.20.1", "0.20.1", &jars);
        let deps: Vec<_> = p.iter().map(|x| (x.dep.as_str(), x.selected.as_str())).collect();
        assert_eq!(deps, vec![("minecraft", "1.20.1"), ("fabricloader", "0.20.1")]);
        assert!(p.iter().all(|x| x.target.is_none() && !x.breaks));
        assert!(check("1.20.4", "0.21.0", &jars).is_empty());
    }

    #[test]
    fn check_breaks() {
        let jars = vec![
            jar("X", vec![meta("x", "1.0.0", &[], &[("y", &["<2"])])]),
            jar("Y", vec![meta("y", "1.5.0", &[], &[])]),
        ];
        let p = check("1.21.1", "0.20.1", &jars);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].owner.as_str(), p[0].dep.as_str(), p[0].range.as_str()), ("X", "y", "breaks <2"));
        assert_eq!((p[0].target.as_deref(), p[0].breaks), (Some("Y"), true));
    }

    #[test]
    fn check_nested_provides_and_top_level_wins() {
        let mut aliased = meta("fabric-api", "0.92.0", &[], &[]);
        aliased.provides = vec!["fabric".into()];
        // A, L 1.0'ı iç içe taşıyor; B, L >=2 istiyor.
        let a = jar("A", vec![meta("a", "1", &[], &[]), meta("lib", "1.0.0", &[], &[])]);
        let b = jar("B", vec![meta("b", "1", &[("lib", &[">=2"]), ("fabric", &["*"])], &[])]);
        let f = jar("F", vec![aliased]);
        let p = check("1.20.1", "0.20.1", &[a.clone(), b.clone(), f.clone()]);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].owner.as_str(), p[0].dep.as_str(), p[0].selected.as_str()), ("B", "lib", "1.0.0"));
        // Üst düzey L 2.0 iç içe olanı geçersiz kılar.
        let top = jar("L", vec![meta("lib", "2.0.0", &[], &[])]);
        assert!(check("1.20.1", "0.20.1", &[a, b, f, top]).is_empty());
    }

    #[test]
    fn nested_lib_with_failing_dependency_is_checked_only_when_effective() {
        // A'nın iç içe lib 1.0'ı fabricloader >=0.99 istiyor, ama üst düzey lib 2.0 seçili.
        let a = jar("A", vec![meta("a", "1", &[], &[]), meta("lib", "1.0.0", &[("fabricloader", &[">=0.99"])], &[])]);
        let top = jar("L", vec![meta("lib", "2.0.0", &[], &[])]);
        assert!(check("1.20.1", "0.20.1", &[a.clone(), top]).is_empty());
        let p = check("1.20.1", "0.20.1", &[a]);
        assert_eq!((p[0].owner.as_str(), p[0].mod_id.as_str()), ("A", "lib"));
    }

    fn prob(owner: &str, target: Option<&str>, breaks: bool) -> Problem {
        Problem {
            owner: owner.into(),
            target: target.map(str::to_string),
            breaks,
            mod_id: "m".into(),
            dep: "d".into(),
            range: "r".into(),
            selected: "s".into(),
        }
    }

    #[test]
    fn to_drop_picks_the_non_core_side() {
        let brought: HashMap<String, Vec<String>> = [
            ("SOD", vec!["sodium", "iris"]),
            ("IRIS", vec!["iris"]),
            ("FAPI", vec!["fabric-api", "zoomify"]),
            ("Z", vec!["zoomify"]),
            ("Y", vec!["yacl-user"]),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.into_iter().map(str::to_string).collect()))
        .collect();
        let core = ["fabric-api", "sodium"];
        let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<std::collections::BTreeSet<_>>();
        // depends: bağımlı çıkar.
        assert_eq!(to_drop(&[prob("IRIS", Some("SOD"), false)], &brought, &core), Ok(set(&["iris"])));
        // breaks, bildiren zorunlu (sodium breaks iris): bozulan (iris) çıkar.
        assert_eq!(to_drop(&[prob("SOD", Some("IRIS"), true)], &brought, &core), Ok(set(&["iris"])));
        // breaks, iki taraf da zorunlu olmayan: bozulan çıkar.
        assert_eq!(to_drop(&[prob("Z", Some("Y"), true)], &brought, &core), Ok(set(&["yacl-user"])));
        // depends, bağımlı zorunlu, hedef değil: hedefi getiren zorunlu olmayanlar da yok -> hata.
        assert!(to_drop(&[prob("FAPI", Some("SOD"), false)], &brought, &core).is_err());
        // depends, bağımlı zorunlu, hedef zorunlu değil: hedef çıkar.
        assert_eq!(to_drop(&[prob("FAPI", Some("Z"), false)], &brought, &core), Ok(set(&["zoomify"])));
        // minecraft/fabricloader: yalnızca bağımlı tarafı var.
        assert_eq!(to_drop(&[prob("Z", None, false)], &brought, &core), Ok(set(&["zoomify"])));
        assert!(to_drop(&[prob("SOD", None, false)], &brought, &core).is_err());
        // Birden çok sorun birleşir.
        assert_eq!(
            to_drop(&[prob("IRIS", Some("SOD"), false), prob("Z", None, false)], &brought, &core),
            Ok(set(&["iris", "zoomify"]))
        );
    }

    fn zip_with(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(body).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn read_jar_parses_top_level_and_nested() {
        let inner = zip_with(&[(
            "fabric.mod.json",
            br#"{"schemaVersion":1,"id":"inner","version":"2.0.0","depends":{"fabricloader":">=0.14"}}"#,
        )]);
        let plain = zip_with(&[("a.class", b"x")]);
        let outer = zip_with(&[
            (
                "fabric.mod.json",
                "\u{feff}{\"schemaVersion\":1,\"id\":\"outer\",\"version\":\"1.0.0\",\"provides\":[\"alias\"],\
                 \"depends\":{\"sodium\":[\"0.5.9\",\"0.5.11\"],\"minecraft\":\"~1.20\"},\
                 \"breaks\":{\"optifabric\":\"*\"},\
                 \"jars\":[{\"file\":\"META-INF/jars/inner.jar\"},{\"file\":\"META-INF/jars/plain.jar\"}]}"
                    .as_bytes(),
            ),
            ("META-INF/jars/inner.jar", &inner),
            ("META-INF/jars/plain.jar", &plain),
        ]);
        let v = read_jar(&outer).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].id.as_str(), v[0].version.as_str()), ("outer", "1.0.0"));
        assert_eq!(v[0].provides, vec!["alias"]);
        assert!(v[0].depends.contains(&("sodium".into(), vec!["0.5.9".into(), "0.5.11".into()])));
        assert!(v[0].depends.contains(&("minecraft".into(), vec!["~1.20".into()])));
        assert_eq!(v[0].breaks, vec![("optifabric".into(), vec!["*".into()])]);
        assert_eq!((v[1].id.as_str(), v[1].version.as_str()), ("inner", "2.0.0"));
    }

    #[test]
    fn read_jar_without_fabric_mod_json_is_invalid() {
        let j = zip_with(&[("a.class", b"x")]);
        assert!(matches!(read_jar(&j), Err(McError::Invalid(_))));
        assert!(matches!(read_jar(b"not a zip"), Err(McError::Invalid(_))));
    }
}
