use std::cmp::Ordering;

fn parts(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// Release sürümlerini sayısal karşılaştırır; eksik parça 0 sayılır.
pub fn cmp_mc(a: &str, b: &str) -> Ordering {
    let (a, b) = (parts(a), parts(b));
    (0..a.len().max(b.len()))
        .map(|i| a.get(i).unwrap_or(&0).cmp(b.get(i).unwrap_or(&0)))
        .find(|o| o.is_ne())
        .unwrap_or(Ordering::Equal)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_scheme_is_greater() {
        assert_eq!(cmp_mc("26.1", "1.21.11"), Ordering::Greater);
    }

    #[test]
    fn numeric_not_lexical() {
        assert_eq!(cmp_mc("1.21.10", "1.21.9"), Ordering::Greater);
        assert_eq!(cmp_mc("1.16.5", "1.21.2"), Ordering::Less);
    }

    #[test]
    fn missing_part_is_zero() {
        assert_eq!(cmp_mc("1.21", "1.21.0"), Ordering::Equal);
    }
}
