//! Minimum-cost assignment (Hungarian algorithm with potentials, O(n²·m)).

/// Stands in for missing or non-finite cells, so they are only used when nothing else fits.
const BIG: f64 = 1.0e9;

/// Minimum-cost assignment of rows to columns.
///
/// Returns, for each row, the column it is assigned to. Rectangular matrices are allowed:
/// with more rows than columns the surplus rows get `None`; with more columns than rows
/// some columns stay unused. Every assignment that can be made is made — callers drop
/// pairs they consider too expensive. Ragged rows are padded, and missing or non-finite
/// cells cost a very large amount. Ties are broken deterministically.
pub fn hungarian(cost: &[Vec<f64>]) -> Vec<Option<usize>> {
    let rows = cost.len();
    let cols = cost.iter().map(Vec::len).max().unwrap_or(0);
    if rows == 0 || cols == 0 {
        return vec![None; rows];
    }
    let cell = |i: usize, j: usize| match cost[i].get(j) {
        Some(c) if c.is_finite() => c.clamp(-BIG, BIG),
        _ => BIG,
    };
    if rows <= cols {
        solve(rows, cols, cell).into_iter().map(Some).collect()
    } else {
        // Assign every column to a row on the transposed matrix.
        let by_col = solve(cols, rows, |j, i| cell(i, j));
        let mut out = vec![None; rows];
        for (j, i) in by_col.into_iter().enumerate() {
            out[i] = Some(j);
        }
        out
    }
}

/// `n <= m`. Returns the column of each row.
fn solve(n: usize, m: usize, a: impl Fn(usize, usize) -> f64) -> Vec<usize> {
    // 1-based, index 0 is the virtual start column / row.
    let mut u = vec![0.0f64; n + 1];
    let mut v = vec![0.0f64; m + 1];
    // p[j]: row assigned to column j (0 = none); way[j]: previous column on the path.
    let mut p = vec![0usize; m + 1];
    let mut way = vec![0usize; m + 1];
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0usize;
        let mut minv = vec![f64::INFINITY; m + 1];
        let mut used = vec![false; m + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = f64::INFINITY;
            let mut j1 = 0usize;
            for j in 1..=m {
                if used[j] {
                    continue;
                }
                let cur = a(i0 - 1, j - 1) - u[i0] - v[j];
                if cur < minv[j] {
                    minv[j] = cur;
                    way[j] = j0;
                }
                if minv[j] < delta {
                    delta = minv[j];
                    j1 = j;
                }
            }
            if j1 == 0 {
                // Unreachable with finite costs; guards against an endless loop.
                break;
            }
            for j in 0..=m {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        // Flip the augmenting path.
        while j0 != 0 {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
        }
    }
    let mut out = vec![0usize; n];
    for j in 1..=m {
        if p[j] != 0 {
            out[p[j] - 1] = j - 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total(cost: &[Vec<f64>], assignment: &[Option<usize>]) -> f64 {
        assignment.iter().enumerate().filter_map(|(i, j)| j.map(|j| cost[i][j])).sum()
    }

    fn assert_valid(assignment: &[Option<usize>], rows: usize, cols: usize) {
        assert_eq!(assignment.len(), rows);
        let mut seen = vec![false; cols];
        for j in assignment.iter().flatten() {
            assert!(!seen[*j], "column {j} assigned twice: {assignment:?}");
            seen[*j] = true;
        }
        assert_eq!(assignment.iter().flatten().count(), rows.min(cols));
    }

    /// Brute force over all injective maps of the smaller side.
    fn best(cost: &[Vec<f64>]) -> f64 {
        fn go(cost: &[Vec<f64>], i: usize, used: &mut Vec<bool>, skips_left: usize) -> f64 {
            if i == cost.len() {
                return 0.0;
            }
            let mut best = f64::INFINITY;
            if skips_left > 0 {
                best = go(cost, i + 1, used, skips_left - 1);
            }
            for j in 0..used.len() {
                if !used[j] {
                    used[j] = true;
                    best = best.min(cost[i][j] + go(cost, i + 1, used, skips_left));
                    used[j] = false;
                }
            }
            best
        }
        let (rows, cols) = (cost.len(), cost[0].len());
        go(cost, 0, &mut vec![false; cols], rows.saturating_sub(cols))
    }

    #[test]
    fn square() {
        let cost = vec![vec![4.0, 1.0, 3.0], vec![2.0, 0.0, 5.0], vec![3.0, 2.0, 2.0]];
        let a = hungarian(&cost);
        assert_eq!(a, vec![Some(1), Some(0), Some(2)]);
        assert_eq!(total(&cost, &a), 5.0);
    }

    #[test]
    fn identity_is_found() {
        let n = 6;
        let cost: Vec<Vec<f64>> =
            (0..n).map(|i| (0..n).map(|j| if i == j { 0.0 } else { 1.0 + (i * j) as f64 }).collect()).collect();
        assert_eq!(hungarian(&cost), (0..n).map(Some).collect::<Vec<_>>());
    }

    #[test]
    fn wide_matrix_leaves_columns_unused() {
        let cost = vec![vec![9.0, 2.0, 7.0, 8.0], vec![6.0, 4.0, 3.0, 7.0]];
        let a = hungarian(&cost);
        assert_valid(&a, 2, 4);
        assert_eq!(a, vec![Some(1), Some(2)]);
    }

    #[test]
    fn tall_matrix_leaves_rows_unassigned() {
        let cost = vec![vec![9.0, 2.0], vec![1.0, 8.0], vec![5.0, 5.0], vec![0.5, 0.7]];
        let a = hungarian(&cost);
        assert_valid(&a, 4, 2);
        assert_eq!(total(&cost, &a), best(&cost));
        assert_eq!(total(&cost, &a), 1.7);
        assert_eq!(a.iter().filter(|x| x.is_none()).count(), 2);
    }

    #[test]
    fn ties_give_a_valid_deterministic_assignment() {
        let cost = vec![vec![1.0; 4]; 4];
        let a = hungarian(&cost);
        assert_valid(&a, 4, 4);
        assert_eq!(a, hungarian(&cost));
        let cost = vec![vec![0.0, 0.0, 1.0], vec![0.0, 0.0, 1.0]];
        let a = hungarian(&cost);
        assert_valid(&a, 2, 3);
        assert_eq!(total(&cost, &a), 0.0);
    }

    #[test]
    fn empty_and_degenerate() {
        assert_eq!(hungarian(&[]), Vec::<Option<usize>>::new());
        assert_eq!(hungarian(&[vec![], vec![]]), vec![None, None]);
        assert_eq!(hungarian(&[vec![3.0]]), vec![Some(0)]);
        // Ragged rows and non-finite cells.
        let a = hungarian(&[vec![f64::NAN, 1.0], vec![0.0]]);
        assert_eq!(a, vec![Some(1), Some(0)]);
        let a = hungarian(&[vec![f64::INFINITY, 1.0], vec![2.0, f64::INFINITY]]);
        assert_eq!(a, vec![Some(1), Some(0)]);
        // Negative costs.
        assert_eq!(hungarian(&[vec![-1.0, -5.0], vec![-2.0, -1.0]]), vec![Some(1), Some(0)]);
    }

    #[test]
    fn matches_brute_force() {
        // Small deterministic pseudo-random matrices of every shape up to 5×5.
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % 20) as f64
        };
        for rows in 1..=5 {
            for cols in 1..=5 {
                for _ in 0..20 {
                    let cost: Vec<Vec<f64>> = (0..rows).map(|_| (0..cols).map(|_| next()).collect()).collect();
                    let a = hungarian(&cost);
                    assert_valid(&a, rows, cols);
                    assert_eq!(total(&cost, &a), best(&cost), "{cost:?} → {a:?}");
                }
            }
        }
    }
}
