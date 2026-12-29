//! The largest part of a one-way road network where every junction can reach every
//! other, so that no address is a dead end a van cannot leave.

/// Whether each node belongs to the largest strongly connected component.
///
/// Kosaraju's algorithm, without recursion so long roads cannot overflow the stack.
pub(crate) fn largest_component(nodes: usize, edges: &[(usize, usize)]) -> Vec<bool> {
    let mut forward = vec![Vec::new(); nodes];
    let mut backward = vec![Vec::new(); nodes];
    for &(from, to) in edges {
        forward[from].push(to);
        backward[to].push(from);
    }

    // First pass: order the nodes by when their search finishes.
    let mut seen = vec![false; nodes];
    let mut finished = Vec::with_capacity(nodes);
    for root in 0..nodes {
        if seen[root] {
            continue;
        }
        seen[root] = true;
        let mut stack = vec![(root, 0)];
        while let Some((node, next)) = stack.last_mut() {
            if let Some(&to) = forward[*node].get(*next) {
                *next += 1;
                if !seen[to] {
                    seen[to] = true;
                    stack.push((to, 0));
                }
            } else {
                finished.push(*node);
                stack.pop();
            }
        }
    }

    // Second pass: each search against the edges, latest finisher first, finds one
    // component.
    let mut component = vec![usize::MAX; nodes];
    let mut sizes = Vec::new();
    for &root in finished.iter().rev() {
        if component[root] != usize::MAX {
            continue;
        }
        let label = sizes.len();
        component[root] = label;
        let mut size = 0;
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            size += 1;
            for &from in &backward[node] {
                if component[from] == usize::MAX {
                    component[from] = label;
                    stack.push(from);
                }
            }
        }
        sizes.push(size);
    }

    let largest = (0..sizes.len()).max_by_key(|&label| sizes[label]);
    component
        .iter()
        .map(|&label| Some(label) == largest)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_roads_that_cannot_be_left_or_reached() {
        // 0, 1 and 2 form a loop. 3 can only be entered, 4 can only be left.
        let edges = [(0, 1), (1, 2), (2, 0), (2, 3), (4, 0)];

        assert_eq!(
            largest_component(5, &edges),
            [true, true, true, false, false]
        );
    }
}
