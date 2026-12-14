//! The syllable graph (design.md C-02 to C-06).

use crate::syllable::{initial_spelling, syllables_with_prefix};
use crate::{FuzzyPair, Syllable, SyllableEdge, SyllablePattern};

/// Longest syllable spelling in the inventory (`shuang`, `zhuang`, `chuang`).
const MAX_SYLLABLE_LEN: usize = 6;
/// C-06: at most 64 chars are considered.
const MAX_GRAPH_LEN: usize = 64;

/// C-06 graph over the first 64 chars of `input`. Edges are sorted by `(start, end)`.
/// Positions are byte offsets; only `a..=z` and `'` can be covered by an edge.
pub fn syllable_graph(input: &str, fuzzy: &[FuzzyPair], abbreviation: bool) -> Vec<SyllableEdge> {
    let bytes = input.as_bytes();
    let n = input
        .char_indices()
        .nth(MAX_GRAPH_LEN)
        .map_or(input.len(), |(idx, _)| idx);
    let mut edges = Vec::new();

    // C-02 and C-05: exact syllables, with fuzzy variants joined into the same edge.
    for i in 0..n {
        if !bytes[i].is_ascii_lowercase() {
            continue;
        }
        for j in (i + 1)..=n.min(i + MAX_SYLLABLE_LEN) {
            if !bytes[j - 1].is_ascii_lowercase() {
                break;
            }
            let span = &input[i..j];
            let Some(exact) = Syllable::parse(span) else {
                continue;
            };
            let mut set = vec![exact];
            for v in fuzzy_variants(span, fuzzy) {
                if !set.contains(&v) {
                    set.push(v);
                }
            }
            let fuzzy_hit = set.len() > 1;
            edges.push(SyllableEdge {
                start: i,
                end: j,
                pattern: SyllablePattern::AnyOf(set),
                fuzzy: fuzzy_hit,
                partial: false,
            });
        }
    }

    // C-02: abbreviation edges, one per initial.
    if abbreviation {
        for i in 0..n {
            if !bytes[i].is_ascii_lowercase() {
                continue;
            }
            for j in (i + 1)..=n.min(i + 2) {
                if !bytes[j - 1].is_ascii_lowercase() {
                    break;
                }
                if let Some(ini) = initial_spelling(&input[i..j]) {
                    edges.push(SyllableEdge {
                        start: i,
                        end: j,
                        pattern: SyllablePattern::Initial(ini),
                        fuzzy: false,
                        partial: false,
                    });
                }
            }
        }
    }

    // C-03: a partial last syllable, when the input ends with a proper prefix of a syllable.
    for i in 0..n {
        if !bytes[i..n].iter().all(|b| b.is_ascii_lowercase()) || i == n {
            continue;
        }
        let span = &input[i..n];
        if Syllable::parse(span).is_some() || initial_spelling(span).is_some() {
            continue;
        }
        let all = syllables_with_prefix(span);
        if all.is_empty() {
            continue;
        }
        // A proper prefix: every match is strictly longer than the span.
        let proper: Vec<Syllable> = all
            .into_iter()
            .filter(|s| s.as_str().len() > span.len())
            .collect();
        if proper.is_empty() {
            continue;
        }
        edges.push(SyllableEdge {
            start: i,
            end: n,
            pattern: SyllablePattern::AnyOf(proper),
            fuzzy: false,
            partial: true,
        });
    }

    edges.sort_by_key(|e| (e.start, e.end));
    edges
}

/// The fuzzy variants of a spelling under the enabled pairs (C-05). Only inventory results are returned.
pub fn fuzzy_variants(span: &str, pairs: &[FuzzyPair]) -> Vec<Syllable> {
    let mut out: Vec<Syllable> = Vec::new();
    for pair in pairs {
        let candidates = match pair {
            FuzzyPair::ZZh => initial_swaps(span, "z", "zh"),
            FuzzyPair::CCh => initial_swaps(span, "c", "ch"),
            FuzzyPair::SSh => initial_swaps(span, "s", "sh"),
            FuzzyPair::LN => initial_swaps(span, "l", "n"),
            FuzzyPair::FH => initial_swaps(span, "f", "h"),
            FuzzyPair::RL => initial_swaps(span, "r", "l"),
            FuzzyPair::AnAng => suffix_swaps(span, "an", "ang"),
            FuzzyPair::EnEng => suffix_swaps(span, "en", "eng"),
            FuzzyPair::InIng => suffix_swaps(span, "in", "ing"),
            FuzzyPair::IanIang => suffix_swaps(span, "ian", "iang"),
            FuzzyPair::UanUang => suffix_swaps(span, "uan", "uang"),
        };
        for c in candidates {
            if let Some(s) = Syllable::parse(&c)
                && s.as_str() != span
                && !out.contains(&s)
            {
                out.push(s);
            }
        }
    }
    out
}

fn initial_swaps(span: &str, a: &str, b: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(rest) = span.strip_prefix(a) {
        out.push(format!("{b}{rest}"));
    }
    if let Some(rest) = span.strip_prefix(b) {
        out.push(format!("{a}{rest}"));
    }
    out
}

fn suffix_swaps(span: &str, a: &str, b: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(head) = span.strip_suffix(a) {
        out.push(format!("{head}{b}"));
    }
    if let Some(head) = span.strip_suffix(b) {
        out.push(format!("{head}{a}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Initial, SyllablePattern};

    fn syl(s: &str) -> Syllable {
        Syllable::parse(s).unwrap()
    }

    #[test]
    fn exact_syllable_gives_one_edge_over_its_span() {
        let edges = syllable_graph("ni", &[], false);
        assert_eq!(edges.len(), 1);
        assert_eq!((edges[0].start, edges[0].end), (0, 2));
        assert!(!edges[0].fuzzy && !edges[0].partial);
        assert_eq!(edges[0].pattern, SyllablePattern::AnyOf(vec![syl("ni")]));
    }

    #[test]
    fn abbreviation_adds_initial_edges_only_when_enabled() {
        assert!(syllable_graph("n", &[], false).is_empty());
        let on = syllable_graph("n", &[], true);
        assert_eq!(on.len(), 1);
        assert_eq!(on[0].pattern, SyllablePattern::Initial(Initial::N));
    }

    #[test]
    fn trailing_proper_prefix_becomes_a_partial_edge() {
        let edges = syllable_graph("bia", &[], false);
        let partial: Vec<_> = edges.iter().filter(|e| e.partial).collect();
        assert_eq!(partial.len(), 1);
        assert_eq!((partial[0].start, partial[0].end), (0, 3));
        match &partial[0].pattern {
            SyllablePattern::AnyOf(set) => {
                assert!(set.contains(&syl("bian")));
                assert!(set.contains(&syl("biao")));
            }
            other => panic!("unexpected pattern {other:?}"),
        }
    }

    #[test]
    fn edges_are_sorted_by_start_then_end() {
        let edges = syllable_graph("xian", &[], true);
        assert!(
            edges
                .windows(2)
                .all(|w| (w[0].start, w[0].end) <= (w[1].start, w[1].end))
        );
    }

    #[test]
    fn uppercase_and_non_letters_are_never_covered() {
        assert!(syllable_graph("NI", &[], true).is_empty());
        assert!(syllable_graph("1", &[], true).is_empty());
    }

    #[test]
    fn graph_stops_at_sixty_four_bytes() {
        let input = "a".repeat(100);
        let edges = syllable_graph(&input, &[], false);
        assert!(!edges.is_empty());
        assert!(edges.iter().all(|e| e.end <= MAX_GRAPH_LEN));
    }

    #[test]
    fn fuzzy_pair_joins_the_variant_into_the_same_edge() {
        let edges = syllable_graph("zi", &[FuzzyPair::ZZh], false);
        assert_eq!(edges.len(), 1);
        assert!(edges[0].fuzzy);
        match &edges[0].pattern {
            SyllablePattern::AnyOf(set) => {
                assert_eq!(set.len(), 2);
                assert!(set.contains(&syl("zi")) && set.contains(&syl("zhi")));
            }
            other => panic!("unexpected pattern {other:?}"),
        }
    }

    #[test]
    fn fuzzy_variants_swap_initials_and_suffixes_both_ways() {
        assert_eq!(fuzzy_variants("zi", &[FuzzyPair::ZZh]), vec![syl("zhi")]);
        assert_eq!(fuzzy_variants("zhi", &[FuzzyPair::ZZh]), vec![syl("zi")]);
        assert_eq!(fuzzy_variants("an", &[FuzzyPair::AnAng]), vec![syl("ang")]);
        assert_eq!(fuzzy_variants("ang", &[FuzzyPair::AnAng]), vec![syl("an")]);
        assert_eq!(
            fuzzy_variants("jian", &[FuzzyPair::IanIang]),
            vec![syl("jiang")]
        );
    }

    #[test]
    fn fuzzy_variants_are_empty_without_a_matching_pair_or_inventory_entry() {
        assert!(fuzzy_variants("ba", &[FuzzyPair::ZZh]).is_empty());
        assert!(fuzzy_variants("zi", &[]).is_empty());
    }
}
