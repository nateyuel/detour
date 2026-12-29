//! A Solomon or Homberger instance, and a check of an answer to it that trusts
//! neither solver.

use anyhow::{Context, Result, bail, ensure};

#[derive(Debug, Clone, Copy)]
pub struct Customer {
    x: f64,
    y: f64,
    pub demand: u32,
    pub ready: f64,
    pub due: f64,
    pub service: f64,
}

#[derive(Debug)]
pub struct Instance {
    pub vehicles: usize,
    pub capacity: u32,
    /// The depot first, then the customers in the order of their numbers.
    pub customers: Vec<Customer>,
}

impl Instance {
    pub fn parse(text: &str) -> Result<Self> {
        let mut rows = text.lines().filter_map(|line| {
            let numbers: Vec<f64> = line
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?;
            (!numbers.is_empty()).then_some(numbers)
        });
        let fleet = rows.next().context("no vehicle line")?;
        ensure!(fleet.len() == 2, "no vehicle line");
        let customers: Vec<Customer> = rows
            .map(|row| {
                let &[_, x, y, demand, ready, due, service] = row.as_slice() else {
                    bail!("a customer line needs seven numbers");
                };
                Ok(Customer {
                    x,
                    y,
                    demand: whole(demand)?,
                    ready,
                    due,
                    service,
                })
            })
            .collect::<Result<_>>()?;
        ensure!(customers.len() > 1, "no customers");
        Ok(Self {
            vehicles: whole(fleet[0])? as usize,
            capacity: whole(fleet[1])?,
            customers,
        })
    }

    pub fn distance(&self, a: usize, b: usize) -> f64 {
        let (a, b) = (self.customers[a], self.customers[b]);
        (a.x - b.x).hypot(a.y - b.y)
    }

    /// Vehicles used and distance driven, if the routes break no rule.
    pub fn check(&self, routes: &[Vec<usize>]) -> Result<(usize, f64)> {
        let mut visited = vec![false; self.customers.len()];
        let depot = self.customers[0];
        let (mut used, mut total) = (0, 0.0);
        for route in routes.iter().filter(|route| !route.is_empty()) {
            used += 1;
            let (mut at, mut time, mut load) = (0, depot.ready, 0);
            for &id in route {
                ensure!(id > 0 && !visited[id], "customer {id} visited twice");
                visited[id] = true;
                let customer = self.customers[id];
                time = (time + self.distance(at, id)).max(customer.ready);
                ensure!(time <= customer.due + 1e-6, "customer {id} is reached late");
                time += customer.service;
                load += customer.demand;
                total += self.distance(at, id);
                at = id;
            }
            total += self.distance(at, 0);
            ensure!(load <= self.capacity, "a vehicle is overloaded");
            ensure!(
                time + self.distance(at, 0) <= depot.due + 1e-6,
                "a vehicle is back after the depot closes"
            );
        }
        ensure!(used <= self.vehicles, "more vehicles than there are");
        ensure!(
            visited[1..].iter().all(|&v| v),
            "a customer was not visited"
        );
        Ok((used, total))
    }
}

fn whole(number: f64) -> Result<u32> {
    ensure!(
        number >= 0.0 && number.fract() == 0.0 && number <= f64::from(u32::MAX),
        "{number} is not a whole number"
    );
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // checked above
    Ok(number as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = "T\nVEHICLE\nNUMBER CAPACITY\n 2 10\nCUSTOMER\nCUST NO.\n\
        0 0 0 0 0 100 0\n1 3 4 6 0 15 1\n2 6 8 6 0 10.5 1\n";

    #[test]
    fn measures_a_good_answer() {
        let instance = Instance::parse(TWO).unwrap();

        let (used, distance) = instance.check(&[vec![1], vec![2]]).unwrap();
        assert_eq!(used, 2);
        assert!((distance - 30.0).abs() < 1e-9);
    }

    #[test]
    fn refuses_every_kind_of_broken_answer() {
        let instance = Instance::parse(TWO).unwrap();

        for (routes, problem) in [
            (vec![vec![1]], "not visited"),
            (vec![vec![1], vec![1, 2]], "twice"),
            (vec![vec![2, 1]], "late"),
            (vec![vec![1, 2]], "late"),
        ] {
            let error = instance.check(&routes).unwrap_err().to_string();
            assert!(error.contains(problem), "{error}");
        }
    }
}
