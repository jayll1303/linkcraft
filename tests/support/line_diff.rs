/// Lines only in `a` (`-`) and only in `b` (`+`), in order; line endings count.
pub fn line_diff(a: &str, b: &str) -> Vec<String> {
    let (a, b): (Vec<&str>, Vec<&str>) = (
        a.split_inclusive('\n').collect(),
        b.split_inclusive('\n').collect(),
    );
    let mut len = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            len[i][j] = if a[i] == b[j] {
                len[i + 1][j + 1] + 1
            } else {
                len[i + 1][j].max(len[i][j + 1])
            };
        }
    }
    let show = |l: &str| l.trim_end_matches(['\r', '\n']).to_string();
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            (i, j) = (i + 1, j + 1);
        } else if j == b.len() || i < a.len() && len[i + 1][j] >= len[i][j + 1] {
            out.push(format!("-{}", show(a[i])));
            i += 1;
        } else {
            out.push(format!("+{}", show(b[j])));
            j += 1;
        }
    }
    out
}
