//! One day as its screens see it, and everything that can happen to it.
//!
//! The state is a function of the accepted commands in order, with no database or
//! network in it. Saving those commands therefore saves the day.

use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

use detour_engine::{Cause, Day, Disruption, Job, JobId, Plan, Reason, Search, Stop, Time, at};
use serde::{Deserialize, Serialize};

use crate::sample::{Customer, Sample};

/// Nothing is planned or reported after this.
pub(crate) const DAY_ENDS: Time = at(18, 0);
/// Urgent calls are numbered from here, well clear of the morning's jobs.
const FIRST_URGENT: JobId = 101;
const CALLERS: [&str; 5] = ["Aldous", "Benitez", "Chowdhury", "Dempsey", "Ekholm"];

/// What a screen can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    VanOff {
        engineer: usize,
        until: Option<Time>,
    },
    RunningLate {
        engineer: usize,
        minutes: u32,
    },
    UrgentCall,
    /// Keep the time a customer was promised.
    Pin {
        job: JobId,
    },
    Unpin {
        job: JobId,
    },
    Apply {
        proposal: u64,
        option: usize,
    },
    Discard {
        proposal: u64,
    },
    Undo,
    Advance {
        minutes: u32,
    },
    /// A customer answers the message about their new time.
    Reply {
        job: JobId,
        answer: Answer,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Works,
    AnotherTime,
}

/// A repair waiting for someone to say yes. Nobody has been told anything.
#[derive(Debug, Clone)]
struct Proposal {
    /// The version that worked these options out.
    id: u64,
    /// The day with everything reported so far.
    draft: Day,
    causes: Vec<String>,
    /// Worked out when first looked at, so replaying a day skips the searches
    /// nobody acted on.
    options: OnceLock<Vec<Plan>>,
}

impl Proposal {
    fn options(&self) -> &[Plan] {
        self.options
            .get_or_init(|| self.draft.repairs(Search::default()))
    }
}

/// A drive that a repair cut short. The plan forgets it, but the van is still
/// somewhere along that road.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Halt {
    /// Sites, as in the travel table.
    from: usize,
    to: usize,
    /// Seconds driven, out of `drive`.
    driven: Time,
    drive: Time,
    at: Time,
}

/// The day as it was before a repair was applied.
#[derive(Debug, Clone)]
struct Before {
    day: Day,
    told: BTreeMap<JobId, Option<Stop>>,
    replies: BTreeMap<JobId, Answer>,
    halted: BTreeMap<usize, Halt>,
    applied_at: Time,
}

#[derive(Debug, Clone)]
pub struct State {
    sample: Arc<Sample>,
    /// Counts accepted commands.
    version: u64,
    live: Day,
    /// Customers who have been told of a change, with what they had before.
    told: BTreeMap<JobId, Option<Stop>>,
    history: Vec<Before>,
    proposal: Option<Proposal>,
    /// What customers have answered about the time they have now.
    replies: BTreeMap<JobId, Answer>,
    /// Vans that stopped between two places, by engineer.
    halted: BTreeMap<usize, Halt>,
}

fn ensure(condition: bool, otherwise: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(otherwise.to_string())
    }
}

/// Whether a customer would see no difference between two visits.
fn same_visit(a: Option<&Stop>, b: Option<&Stop>) -> bool {
    a.map(|s| (s.engineer, s.start)) == b.map(|s| (s.engineer, s.start))
}

pub(crate) fn clock(time: Time) -> String {
    format!("{:02}:{:02}", time / 3600, time / 60 % 60)
}

impl State {
    #[must_use]
    pub fn new(sample: Arc<Sample>) -> Self {
        Self {
            live: sample.day.clone(),
            sample,
            version: 0,
            told: BTreeMap::new(),
            history: Vec::new(),
            proposal: None,
            replies: BTreeMap::new(),
            halted: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Do what was asked, or say why not and change nothing.
    ///
    /// # Errors
    ///
    /// With a sentence for the person who asked.
    pub fn apply(&mut self, command: Command) -> Result<(), String> {
        match command {
            Command::VanOff { engineer, until } => self.van_off(engineer, until)?,
            Command::RunningLate { engineer, minutes } => self.running_late(engineer, minutes)?,
            Command::UrgentCall => self.urgent_call()?,
            Command::Pin { job } => self.pin(job)?,
            Command::Unpin { job } => self.unpin(job)?,
            Command::Apply { proposal, option } => self.accept(proposal, option)?,
            Command::Discard { proposal } => {
                self.current(proposal)?;
                self.proposal = None;
            }
            Command::Undo => self.undo()?,
            Command::Advance { minutes } => self.advance(minutes)?,
            Command::Reply { job, answer } => self.reply(job, answer)?,
        }
        self.version += 1;
        Ok(())
    }

    /// Pass over a saved command that no longer applies. It keeps its number, so
    /// the next one does not take it.
    pub fn skip(&mut self) {
        self.version += 1;
    }

    /// The day including what has been reported but not yet acted on.
    fn reported(&self) -> &Day {
        self.proposal.as_ref().map_or(&self.live, |p| &p.draft)
    }

    fn name(&self, engineer: usize) -> Result<&str, String> {
        let member = self.live.team().get(engineer);
        member
            .map(|m| m.name.as_str())
            .ok_or_else(|| "There is no such engineer.".to_string())
    }

    /// Whether the engineer's van is already off with no time of return.
    fn gone_for_the_day(&self, engineer: usize) -> bool {
        let away = self.reported().away(engineer);
        away.iter().any(|a| a.until.is_none())
    }

    fn van_off(&mut self, engineer: usize, until: Option<Time>) -> Result<(), String> {
        let name = self.name(engineer)?;
        ensure(
            !self.gone_for_the_day(engineer),
            "That van is already off the road.",
        )?;
        let cause = match until {
            Some(until) => {
                ensure(
                    until > self.live.now() && until <= DAY_ENDS,
                    "Pick a time later today.",
                )?;
                format!("{name} is out until {}", clock(until))
            }
            None => format!("{name}'s van broke down"),
        };
        self.report(Disruption::VanOff { engineer, until }, cause);
        Ok(())
    }

    fn running_late(&mut self, engineer: usize, minutes: u32) -> Result<(), String> {
        let cause = format!("{} is running {minutes} min late", self.name(engineer)?);
        ensure(
            (5..=240).contains(&minutes),
            "A delay is between 5 minutes and 4 hours.",
        )?;
        ensure(
            !self.gone_for_the_day(engineer),
            "That van is off the road.",
        )?;
        let day = self.reported();
        let remaining = day.routes()[engineer]
            .iter()
            .any(|id| day.stops()[id].end > day.now());
        ensure(remaining, "That engineer has nothing left to do today.")?;
        let by = minutes * 60;
        self.report(Disruption::RunningLate { engineer, by }, cause);
        Ok(())
    }

    fn urgent_call(&mut self) -> Result<(), String> {
        let day = self.reported();
        let calls = day.jobs().keys().filter(|&&id| id >= FIRST_URGENT).count();
        let spare = self.sample.spares.get(calls);
        let spare = spare.ok_or("The sample day has no more callers.")?;
        let from = day.now() + 10 * 60;
        ensure(
            from <= at(16, 0),
            "It is too late to take another call today.",
        )?;
        let id = FIRST_URGENT + u32::try_from(calls).map_err(|e| e.to_string())?;
        let job = Job {
            site: spare.site,
            duration: 60 * 60,
            from,
            to: from + 2 * 3600,
            heat_pump: false,
        };
        let cause = format!("Urgent call from {}", CALLERS[calls % CALLERS.len()]);
        self.report(Disruption::NewJob { id, job }, cause);
        Ok(())
    }

    /// Add something that happened to the proposal, or start one.
    fn report(&mut self, disruption: Disruption, cause: String) {
        let (mut draft, mut causes) = match self.proposal.take() {
            Some(proposal) => (proposal.draft, proposal.causes),
            None => (self.live.clone(), Vec::new()),
        };
        draft.disrupt(disruption);
        causes.push(cause);
        self.propose(draft, causes);
    }

    fn propose(&mut self, draft: Day, causes: Vec<String>) {
        self.proposal = Some(Proposal {
            id: self.version + 1,
            draft,
            causes,
            options: OnceLock::new(),
        });
    }

    fn open(&mut self) -> Result<&mut Proposal, String> {
        let proposal = self.proposal.as_mut();
        proposal.ok_or_else(|| "There is no repair waiting.".to_string())
    }

    /// The proposal, if it is still the one the person was looking at.
    fn current(&mut self, id: u64) -> Result<&mut Proposal, String> {
        let proposal = self.open()?;
        ensure(
            proposal.id == id,
            "The day moved on. Here is the repair as it stands now.",
        )?;
        Ok(proposal)
    }

    fn pin(&mut self, job: JobId) -> Result<(), String> {
        let promised = self.live.stops().get(&job).copied();
        let proposal = self.open()?;
        let promised = promised.ok_or("That customer has not been given a time.")?;
        ensure(
            promised.depart >= proposal.draft.now(),
            "That visit is already under way.",
        )?;
        ensure(
            !proposal.draft.pins().contains_key(&job),
            "That time is already being kept.",
        )?;
        let (mut draft, causes) = (proposal.draft.clone(), proposal.causes.clone());
        draft.disrupt(Disruption::Pin {
            job,
            start: promised.start,
        });
        self.propose(draft, causes);
        Ok(())
    }

    fn unpin(&mut self, job: JobId) -> Result<(), String> {
        let proposal = self.open()?;
        ensure(
            proposal.draft.pins().contains_key(&job),
            "That time is not being kept.",
        )?;
        let (mut draft, causes) = (proposal.draft.clone(), proposal.causes.clone());
        draft.unpin(job);
        self.propose(draft, causes);
        Ok(())
    }

    fn accept(&mut self, id: u64, option: usize) -> Result<(), String> {
        let proposal = self.current(id)?;
        let plan = proposal.options().get(option).cloned();
        let plan = plan.ok_or("There is no such option.")?;
        let mut day = proposal.draft.clone();
        day.apply(&plan);

        self.history.push(Before {
            day: self.live.clone(),
            told: self.told.clone(),
            replies: self.replies.clone(),
            halted: self.halted.clone(),
            applied_at: self.live.now(),
        });
        for id in plan.told.iter().chain(&plan.missed) {
            self.told.insert(*id, self.live.stops().get(id).copied());
        }
        // An answer stands only while the time it was about does.
        let (old, new) = (self.live.stops(), day.stops());
        self.replies
            .retain(|id, _| same_visit(old.get(id), new.get(id)));
        self.halted = (0..day.team().len())
            .filter_map(|engineer| Some((engineer, self.halt(engineer, &day)?)))
            .collect();
        self.live = day;
        self.proposal = None;
        Ok(())
    }

    /// Where an engineer's drive ends early if `next` replaces the live plan.
    fn halt(&self, engineer: usize, next: &Day) -> Option<Halt> {
        let now = self.live.now();
        let broke = next.away(engineer).iter().filter(|a| {
            a.cause == Cause::VanOff && a.since <= now && a.until.is_none_or(|until| until > now)
        });
        let at = broke.map(|a| a.since).min().unwrap_or(now);
        let stops = self.live.stops();
        let route = &self.live.routes()[engineer];
        let latest = route.iter().rposition(|id| stops[id].depart <= at);
        let old = self.halted.get(&engineer).copied();
        // Still where an earlier repair left it.
        if old.is_some_and(|h| latest.is_none_or(|i| stops[&route[i]].depart < h.at)) {
            return old;
        }
        let index = latest?;
        let stop = stops[&route[index]];
        if stop.end <= at || next.stops().get(&route[index]) == Some(&stop) {
            return None;
        }
        let site = |id: &JobId| self.live.jobs()[id].site;
        Some(Halt {
            from: index.checked_sub(1).map_or(0, |i| site(&route[i])),
            to: site(&route[index]),
            driven: (at - stop.depart).min(stop.drive),
            drive: stop.drive,
            at,
        })
    }

    fn reply(&mut self, job: JobId, answer: Answer) -> Result<(), String> {
        ensure(
            self.told.contains_key(&job),
            "There is no change to answer.",
        )?;
        let stop = self.live.stops().get(&job);
        let stop = stop.ok_or("That visit is no longer on today's plan.")?;
        ensure(
            stop.depart >= self.live.now(),
            "That visit is already under way.",
        )?;
        ensure(
            self.replies.get(&job) != Some(&answer),
            "That answer is already in.",
        )?;
        self.replies.insert(job, answer);
        Ok(())
    }

    /// The day before the last repair, unless a van has since left because of it.
    fn undone(&self) -> Result<Day, String> {
        let before = self.history.last().ok_or("There is nothing to undo.")?;
        let mut day = before.day.clone();
        let now = self.live.now();
        day.advance(now);
        let (new, old) = (self.live.stops(), day.stops());
        let still_to_leave = |stop: Option<&Stop>| stop.is_none_or(|s| s.depart >= now);
        let nothing_left_on_it = now == before.applied_at
            || new.keys().chain(old.keys()).all(|id| {
                new.get(id) == old.get(id)
                    || (still_to_leave(new.get(id)) && still_to_leave(old.get(id)))
            });
        ensure(
            nothing_left_on_it,
            "Too late to undo: a van has already left on the new plan.",
        )?;
        Ok(day)
    }

    fn undo(&mut self) -> Result<(), String> {
        ensure(
            self.proposal.is_none(),
            "Apply or discard the waiting repair first.",
        )?;
        let day = self.undone()?;
        if let Some(before) = self.history.pop() {
            let (old, new) = (self.live.stops(), day.stops());
            let mut replies = before.replies;
            for (id, &answer) in &self.replies {
                if same_visit(old.get(id), new.get(id)) {
                    replies.insert(*id, answer);
                }
            }
            replies.retain(|id, _| before.told.contains_key(id));
            self.replies = replies;
            self.halted = before.halted;
            self.live = day;
            self.told = before.told;
        }
        Ok(())
    }

    fn advance(&mut self, minutes: u32) -> Result<(), String> {
        ensure(
            (1..=60).contains(&minutes),
            "The clock moves up to an hour at a time.",
        )?;
        ensure(self.live.now() < DAY_ENDS, "The day is over.")?;
        let now = (self.live.now() + minutes * 60).min(DAY_ENDS);
        self.live.advance(now);
        if let Some(proposal) = &mut self.proposal {
            // Worked out before the clock moves, as the screens saw them.
            proposal.options();
            proposal.draft.advance(now);
            // Keep the options while every one can still be done as written.
            if !proposal
                .options()
                .iter()
                .all(|p| proposal.draft.still_holds(p))
            {
                let (draft, causes) = (proposal.draft.clone(), proposal.causes.clone());
                self.propose(draft, causes);
            }
        }
        Ok(())
    }

    fn customer(&self, id: JobId) -> Customer {
        if let Some(customer) = self.sample.customers.get(&id) {
            return customer.clone();
        }
        let call = (id - FIRST_URGENT) as usize;
        let spare = &self.sample.spares[call];
        Customer {
            name: CALLERS[call % CALLERS.len()].to_string(),
            kind: "No heating, urgent".to_string(),
            street: spare.street.clone(),
            number: 14,
            position: spare.position,
        }
    }

    /// Everything a screen draws.
    #[must_use]
    pub fn view(&self) -> View {
        let day = self.reported();
        let team = day.team().iter().enumerate();
        View {
            version: self.version,
            now: day.now(),
            depot: self.sample.depot,
            team: team
                .map(|(engineer, member)| Member {
                    name: member.name.clone(),
                    heat_pumps: member.heat_pumps,
                    away: day.away(engineer).to_vec(),
                })
                .collect(),
            jobs: day
                .jobs()
                .iter()
                .map(|(&id, &job)| {
                    let customer = self.customer(id);
                    (id, VisitView::new(customer, job))
                })
                .collect(),
            routes: self.live.routes().to_vec(),
            stops: self.live.stops().clone(),
            told: self.told.clone(),
            replies: self.replies.clone(),
            halted: self.halted.clone(),
            can_undo: self.proposal.is_none() && self.undone().is_ok(),
            proposal: self.proposal.as_ref().map(|p| ProposalView {
                id: p.id,
                causes: p.causes.clone(),
                pins: p.draft.pins().keys().copied().collect(),
                options: p
                    .options()
                    .iter()
                    .map(|plan| OptionView {
                        reasons: plan
                            .told
                            .iter()
                            .map(|&id| (id, p.draft.explain(plan, id)))
                            .collect(),
                        plan: plan.clone(),
                    })
                    .collect(),
            }),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct View {
    pub version: u64,
    pub now: Time,
    pub depot: detour_roads::Position,
    pub team: Vec<Member>,
    pub jobs: BTreeMap<JobId, VisitView>,
    pub routes: Vec<Vec<JobId>>,
    pub stops: BTreeMap<JobId, Stop>,
    pub told: BTreeMap<JobId, Option<Stop>>,
    pub replies: BTreeMap<JobId, Answer>,
    pub halted: BTreeMap<usize, Halt>,
    pub can_undo: bool,
    pub proposal: Option<ProposalView>,
}

#[derive(Debug, Serialize)]
pub struct Member {
    pub name: String,
    pub heat_pumps: bool,
    pub away: Vec<detour_engine::Away>,
}

#[derive(Debug, Serialize)]
pub struct VisitView {
    #[serde(flatten)]
    pub customer: Customer,
    pub from: Time,
    pub to: Time,
    pub duration: Time,
    pub heat_pump: bool,
    /// Where the visit is on the road network. The depot is 0.
    pub site: usize,
}

impl VisitView {
    fn new(customer: Customer, job: Job) -> Self {
        Self {
            customer,
            from: job.from,
            to: job.to,
            duration: job.duration,
            heat_pump: job.heat_pump,
            site: job.site,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ProposalView {
    pub id: u64,
    pub causes: Vec<String>,
    pub pins: Vec<JobId>,
    pub options: Vec<OptionView>,
}

#[derive(Debug, Serialize)]
pub struct OptionView {
    #[serde(flatten)]
    pub plan: Plan,
    /// Why each customer who would be told has a new time.
    pub reasons: BTreeMap<JobId, Vec<Reason>>,
}
