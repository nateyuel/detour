//! The search: put waiting jobs where they hurt least, then improve by moving,
//! swapping, and tearing out small groups to place them again.
//!
//! It knows nothing about vans or customers. A [`Problem`] says what a route costs,
//! so the same search is measured on published benchmarks.

/// The most jobs torn out in one round.
const MOST_TORN_OUT: usize = 14;
/// How many rounds back a draft is compared with.
const MEMORY: usize = 200;

/// What the search needs to know. Vehicles and jobs are plain numbers.
pub trait Problem {
    /// The cost of one vehicle visiting `route` in order. Lower is better.
    fn cost(&self, vehicle: usize, route: impl Iterator<Item = u32>) -> i64;
    /// Whether the vehicle may ever take the job.
    fn serves(&self, vehicle: usize, job: u32) -> bool;
    /// The cost of leaving the job undone. A dearer placement is not worth it.
    fn unplaced(&self, job: u32) -> i64;
    /// Of two equally urgent jobs, the one with the earlier deadline goes first.
    fn deadline(&self, job: u32) -> u32;
    /// How unalike two jobs are. Alike ones are torn out together.
    fn apart(&self, a: u32, b: u32) -> u64;
}

/// Each vehicle's jobs in order, and the jobs nobody has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    pub tails: Vec<Vec<u32>>,
    pub missed: Vec<u32>,
}

/// Small, fast and repeatable. Quality of randomness hardly matters here.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n as u64).unwrap_or(0)
    }
}

struct Solver<'a, P> {
    problem: &'a P,
    /// Vehicles that can take work.
    can: &'a [usize],
}

/// Where a job would go, and what that adds to the cost.
#[derive(Clone, Copy)]
struct Spot {
    added: i64,
    engineer: usize,
    at: usize,
}

impl<P: Problem> Solver<'_, P> {
    fn route_cost(&self, vehicle: usize, tail: &[u32]) -> i64 {
        self.problem.cost(vehicle, tail.iter().copied())
    }

    fn total(&self, draft: &Draft) -> i64 {
        let routes: i64 = self
            .can
            .iter()
            .map(|&e| self.route_cost(e, &draft.tails[e]))
            .sum();
        routes
            + draft
                .missed
                .iter()
                .map(|&id| self.problem.unplaced(id))
                .sum::<i64>()
    }

    /// The best place for `id` in one route.
    fn best_in(&self, engineer: usize, tail: &[u32], id: u32) -> Option<Spot> {
        if !self.problem.serves(engineer, id) {
            return None;
        }
        let base = self.route_cost(engineer, tail);
        (0..=tail.len())
            .map(|at| {
                let with = tail[..at]
                    .iter()
                    .copied()
                    .chain([id])
                    .chain(tail[at..].iter().copied());
                Spot {
                    added: self.problem.cost(engineer, with) - base,
                    engineer,
                    at,
                }
            })
            .min_by_key(|spot| spot.added)
    }

    /// Place the waiting jobs, always the one that would lose most by waiting.
    fn insert(&self, draft: &mut Draft, mut waiting: Vec<u32>) {
        // For each waiting job, its best place with each engineer.
        let mut spots: Vec<Vec<Option<Spot>>> = waiting
            .iter()
            .map(|&id| {
                self.can
                    .iter()
                    .map(|&e| self.best_in(e, &draft.tails[e], id))
                    .collect()
            })
            .collect();
        while !waiting.is_empty() {
            let mut choice: Option<(i64, u32, usize, Option<Spot>)> = None;
            for (index, &id) in waiting.iter().enumerate() {
                let mut best: Option<Spot> = None;
                let mut next = self.problem.unplaced(id);
                for &spot in spots[index].iter().flatten() {
                    if best.is_none_or(|b| spot.added < b.added) {
                        next = next.min(best.map_or(next, |b| b.added));
                        best = Some(spot);
                    } else {
                        next = next.min(spot.added);
                    }
                }
                let best = best.filter(|b| b.added < self.problem.unplaced(id));
                let regret = best.map_or(0, |b| next - b.added);
                let to = self.problem.deadline(id);
                if choice.is_none_or(|(r, t, ..)| {
                    (regret, std::cmp::Reverse(to)) > (r, std::cmp::Reverse(t))
                }) {
                    choice = Some((regret, to, index, best));
                }
            }
            let Some((_, _, index, spot)) = choice else {
                break;
            };
            let id = waiting.swap_remove(index);
            spots.swap_remove(index);
            let Some(spot) = spot else {
                draft.missed.push(id);
                continue;
            };
            draft.tails[spot.engineer].insert(spot.at, id);
            // Only the route that grew has new best places.
            if let Some(column) = self.can.iter().position(|&e| e == spot.engineer) {
                for (row, &waiting) in spots.iter_mut().zip(&waiting) {
                    row[column] = self.best_in(spot.engineer, &draft.tails[spot.engineer], waiting);
                }
            }
        }
    }

    /// Move or swap one job at a time while that lowers the cost.
    fn polish(&self, draft: &mut Draft) {
        let mut costs: Vec<i64> = (0..draft.tails.len())
            .map(|e| self.route_cost(e, &draft.tails[e]))
            .collect();
        let mut improved = true;
        while improved {
            improved = false;
            for &a in self.can {
                for &b in self.can {
                    improved |= self.move_one(draft, &mut costs, a, b);
                    if a < b {
                        improved |= self.swap_one(draft, &mut costs, a, b);
                    }
                }
            }
        }
    }

    /// Make the first move of one job from `a` to `b` that lowers the cost.
    fn move_one(&self, draft: &mut Draft, costs: &mut [i64], a: usize, b: usize) -> bool {
        for from in 0..draft.tails[a].len() {
            let id = draft.tails[a][from];
            let mut without = draft.tails[a].clone();
            without.remove(from);
            let target = if a == b { &without } else { &draft.tails[b] };
            let Some(spot) = self.best_in(b, target, id) else {
                continue;
            };
            let mut with = target.clone();
            with.insert(spot.at, id);
            let new_b = self.route_cost(b, &with);
            if a == b {
                if new_b < costs[a] {
                    draft.tails[a] = with;
                    costs[a] = new_b;
                    return true;
                }
                continue;
            }
            let new_a = self.route_cost(a, &without);
            if new_a + new_b < costs[a] + costs[b] {
                draft.tails[a] = without;
                draft.tails[b] = with;
                costs[a] = new_a;
                costs[b] = new_b;
                return true;
            }
        }
        false
    }

    /// Make the first exchange of a job between `a` and `b` that lowers the cost.
    fn swap_one(&self, draft: &mut Draft, costs: &mut [i64], a: usize, b: usize) -> bool {
        for i in 0..draft.tails[a].len() {
            for j in 0..draft.tails[b].len() {
                let mut x = draft.tails[a].clone();
                let mut y = draft.tails[b].clone();
                std::mem::swap(&mut x[i], &mut y[j]);
                let (new_a, new_b) = (self.route_cost(a, &x), self.route_cost(b, &y));
                if new_a + new_b < costs[a] + costs[b] {
                    draft.tails[a] = x;
                    draft.tails[b] = y;
                    costs[a] = new_a;
                    costs[b] = new_b;
                    return true;
                }
            }
        }
        false
    }

    /// Take some jobs out, to be placed again. Different shapes of hole let the
    /// search reach different answers.
    fn ruin(&self, draft: &mut Draft, random: &mut Random) -> Vec<u32> {
        let mut waiting = std::mem::take(&mut draft.missed);
        let placed: Vec<u32> = draft.tails.iter().flatten().copied().collect();
        if placed.is_empty() {
            return waiting;
        }
        let most = placed.len().min(3 + placed.len() / 8).min(MOST_TORN_OUT);
        let take = 2 + random.below(most.saturating_sub(1).max(1));
        let torn = match random.below(10) {
            // One whole round, which is how a vehicle is saved.
            0 => Self::one_round(draft, random),
            1 => (0..take)
                .map(|_| placed[random.below(placed.len())])
                .collect(),
            2..=4 => {
                let mut near = self.near(&placed, random);
                near.truncate(take);
                near
            }
            _ => self.strings(draft, &placed, take, random),
        };
        for tail in &mut draft.tails {
            tail.retain(|id| !torn.contains(id));
        }
        waiting.extend(torn.into_iter().filter(|id| placed.contains(id)));
        waiting.sort_unstable();
        waiting.dedup();
        waiting
    }

    /// All placed jobs, those most like a random one first.
    fn near(&self, placed: &[u32], random: &mut Random) -> Vec<u32> {
        let seed = placed[random.below(placed.len())];
        let mut near = placed.to_vec();
        near.sort_by_cached_key(|&id| self.problem.apart(seed, id));
        near
    }

    /// The shorter of two rounds picked at random.
    fn one_round(draft: &Draft, random: &mut Random) -> Vec<u32> {
        let used: Vec<&Vec<u32>> = draft.tails.iter().filter(|t| !t.is_empty()).collect();
        let (a, b) = (random.below(used.len()), random.below(used.len()));
        if used[a].len() <= used[b].len() {
            used[a].clone()
        } else {
            used[b].clone()
        }
    }

    /// A run of consecutive visits from each of several neighbouring rounds.
    fn strings(&self, draft: &Draft, placed: &[u32], take: usize, random: &mut Random) -> Vec<u32> {
        let mut torn: Vec<u32> = Vec::new();
        let mut visited = vec![false; draft.tails.len()];
        for id in self.near(placed, random) {
            if torn.len() >= take {
                break;
            }
            let Some((vehicle, at)) = draft.tails.iter().enumerate().find_map(|(v, tail)| {
                let at = tail.iter().position(|&other| other == id)?;
                (!visited[v]).then_some((v, at))
            }) else {
                continue;
            };
            visited[vehicle] = true;
            let tail = &draft.tails[vehicle];
            let length = 1 + random.below(tail.len().min(take - torn.len()));
            let first = at.saturating_sub(random.below(length));
            torn.extend(&tail[first.min(tail.len() - length)..][..length]);
        }
        torn
    }

    /// Place jobs one after another in the order given, each where it costs least.
    /// Cheaper than weighing regrets, and it makes different mistakes.
    fn insert_in_turn(&self, draft: &mut Draft, waiting: Vec<u32>) {
        for id in waiting {
            let best = self
                .can
                .iter()
                .filter_map(|&v| self.best_in(v, &draft.tails[v], id))
                .min_by_key(|spot| spot.added);
            match best {
                Some(spot) if spot.added < self.problem.unplaced(id) => {
                    draft.tails[spot.engineer].insert(spot.at, id);
                }
                _ => draft.missed.push(id),
            }
        }
    }

    fn rebuild(&self, draft: &mut Draft, mut waiting: Vec<u32>, random: &mut Random) {
        match random.below(3) {
            0 => return self.insert(draft, waiting),
            // In no particular order.
            1 => {
                for i in (1..waiting.len()).rev() {
                    waiting.swap(i, random.below(i + 1));
                }
            }
            _ => waiting.sort_by_key(|&id| (self.problem.deadline(id), id)),
        }
        self.insert_in_turn(draft, waiting);
    }
}

/// Place `waiting` into `tails`, then keep improving until `again` says to stop.
/// The same input, seed and number of rounds give the same answer.
pub fn improve<P: Problem>(
    problem: &P,
    can: &[usize],
    tails: Vec<Vec<u32>>,
    waiting: Vec<u32>,
    seed: u64,
    mut again: impl FnMut() -> bool,
) -> Draft {
    let solver = Solver { problem, can };
    let mut best = Draft {
        tails,
        missed: Vec::new(),
    };
    solver.insert(&mut best, waiting);
    solver.polish(&mut best);
    let mut best_cost = solver.total(&best);
    let (mut current, mut cost) = (best.clone(), best_cost);
    // Late acceptance: a draft is kept if it beats what was held a while ago, so
    // the search can walk through worse answers to reach better ones.
    let mut history = [best_cost; MEMORY];
    let mut random = Random(seed.max(1));
    let mut round = 0;
    while again() {
        let mut draft = current.clone();
        let waiting = solver.ruin(&mut draft, &mut random);
        solver.rebuild(&mut draft, waiting, &mut random);
        let new = solver.total(&draft);
        if new < best_cost {
            solver.polish(&mut draft);
            best_cost = solver.total(&draft);
            best = draft.clone();
            (current, cost) = (draft, best_cost);
        } else if new <= cost || new < history[round % MEMORY] {
            (current, cost) = (draft, new);
        }
        let held = &mut history[round % MEMORY];
        *held = (*held).min(cost);
        round += 1;
    }
    best
}
