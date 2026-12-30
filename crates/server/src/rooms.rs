//! Each open day is a room: one task owns it, takes commands one at a time, saves
//! each accepted one and shows the result to every screen.

use std::{collections::HashMap, sync::Arc, time::Duration};

use anyhow::{Context, Result};
use sqlx::PgPool;
use tokio::sync::{Mutex, OnceCell, Semaphore, mpsc, oneshot, watch};
use uuid::Uuid;

use crate::{
    sample::Sample,
    state::{Command, State, View},
    store,
};

/// A room nobody watches is put away after this long.
const IDLE: Duration = Duration::from_mins(10);
/// Far more than a person would make, and it bounds what a day can cost to replay.
const MOST_EVENTS: u64 = 500;

type Snapshot = Arc<str>;
type Reply = oneshot::Sender<Result<(), String>>;

/// What a screen holds: the day as it changes, and a way to ask for changes.
#[derive(Debug)]
pub struct Seat {
    pub snapshots: watch::Receiver<Snapshot>,
    commands: mpsc::Sender<(Command, Reply)>,
}

impl Seat {
    /// # Errors
    ///
    /// With a sentence for the person who asked.
    pub async fn send(&self, command: Command) -> Result<(), String> {
        let gone = || "The day was loaded again. Please repeat that.".to_string();
        let (reply, answer) = oneshot::channel();
        let sent = self.commands.send((command, reply)).await;
        sent.map_err(|_| gone())?;
        answer.await.map_err(|_| gone())?
    }
}

struct Room {
    commands: mpsc::Sender<(Command, Reply)>,
    snapshots: Arc<watch::Sender<Snapshot>>,
}

impl Room {
    fn seat(&self) -> Seat {
        Seat {
            snapshots: self.snapshots.subscribe(),
            commands: self.commands.clone(),
        }
    }
}

#[derive(Clone)]
pub struct Rooms {
    pool: PgPool,
    sample: Arc<OnceCell<Arc<Sample>>>,
    ready: Arc<OnceCell<()>>,
    open: Arc<Mutex<HashMap<Uuid, Room>>>,
    /// One turn for each core. More searches at once would only slow each other and
    /// everyone who is waiting for something small.
    searches: Arc<Semaphore>,
}

impl std::fmt::Debug for Rooms {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rooms").finish_non_exhaustive()
    }
}

#[derive(serde::Serialize)]
struct Message<'a> {
    r#type: &'static str,
    #[serde(flatten)]
    view: &'a View,
}

fn snapshot(state: &State) -> Result<Snapshot> {
    let view = state.view();
    let message = Message {
        r#type: "state",
        view: &view,
    };
    Ok(serde_json::to_string(&message)?.into())
}

impl Rooms {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        Self {
            pool,
            sample: Arc::default(),
            ready: Arc::default(),
            open: Arc::default(),
            searches: Arc::new(Semaphore::new(cores)),
        }
    }

    /// The sample day, built the first time it is needed.
    ///
    /// # Errors
    ///
    /// If the built-in data cannot be read.
    pub async fn sample(&self) -> Result<Arc<Sample>> {
        let build = || async {
            let built = tokio::task::spawn_blocking(Sample::load).await?;
            built.map(Arc::new)
        };
        self.sample.get_or_try_init(build).await.cloned()
    }

    /// Make sure the tables exist. Tried again next time if the database is away.
    async fn database(&self) -> Result<&PgPool> {
        self.ready
            .get_or_try_init(|| store::prepare(&self.pool))
            .await?;
        Ok(&self.pool)
    }

    /// A new day of its own.
    ///
    /// # Errors
    ///
    /// If the database cannot be written.
    pub async fn create(&self) -> Result<Uuid> {
        store::create_day(self.database().await?).await
    }

    /// Delete days past their time.
    ///
    /// # Errors
    ///
    /// If the database cannot be written.
    pub async fn purge(&self) -> Result<u64> {
        store::purge(self.database().await?).await
    }

    /// Whether today's messages leave room for one more.
    ///
    /// # Errors
    ///
    /// If the database cannot be written.
    pub async fn count_message(&self, most: i32) -> Result<bool> {
        store::count_message(self.database().await?, most).await
    }

    /// Take a seat in a day's room, opening it from its events if need be.
    /// `None` if there is no such day.
    ///
    /// # Errors
    ///
    /// If the database cannot be read.
    pub async fn join(&self, id: Uuid) -> Result<Option<Seat>> {
        if let Some(room) = self.open.lock().await.get(&id) {
            return Ok(Some(room.seat()));
        }
        // Loaded without the lock, so a long day keeps nobody else waiting.
        let Some(events) = store::events(self.database().await?, id).await? else {
            return Ok(None);
        };
        let sample = self.sample().await?;
        let turn = self.searches.acquire().await.context("a turn to search")?;
        let (state, first) = tokio::task::spawn_blocking(move || {
            let state = replay(sample, events);
            snapshot(&state).map(|first| (state, first))
        })
        .await
        .context("replaying the day")??;
        drop(turn);

        let mut open = self.open.lock().await;
        // Another screen may have opened it in the meantime.
        if let Some(room) = open.get(&id) {
            return Ok(Some(room.seat()));
        }
        let (commands, inbox) = mpsc::channel(32);
        let room = Room {
            commands,
            snapshots: Arc::new(watch::Sender::new(first)),
        };
        let seat = room.seat();
        tokio::spawn(
            self.clone()
                .run(id, state, inbox, Arc::clone(&room.snapshots)),
        );
        open.insert(id, room);
        Ok(Some(seat))
    }

    async fn run(
        self,
        id: Uuid,
        mut state: State,
        mut inbox: mpsc::Receiver<(Command, Reply)>,
        snapshots: Arc<watch::Sender<Snapshot>>,
    ) {
        loop {
            match tokio::time::timeout(IDLE, inbox.recv()).await {
                Ok(Some((command, reply))) => {
                    let outcome = match self.handle(id, &mut state, command, &snapshots).await {
                        Ok(outcome) => outcome,
                        Err(error) => {
                            // It may or may not have been saved. Close the room, so
                            // that every screen comes back to what the database has.
                            tracing::error!(day = %id, %error, "could not save a change");
                            self.open.lock().await.remove(&id);
                            let unsure = "That may not have been saved. Loading the day again.";
                            let _ = reply.send(Err(unsure.to_string()));
                            break;
                        }
                    };
                    // The screen may have gone; the day has changed all the same.
                    let _ = reply.send(outcome);
                }
                Ok(None) => break,
                Err(_) => {
                    let mut open = self.open.lock().await;
                    if snapshots.receiver_count() == 0 && inbox.is_empty() {
                        open.remove(&id);
                        break;
                    }
                }
            }
        }
    }

    /// Change the day only once the change is saved. The inner result is the answer
    /// for the person who asked.
    async fn handle(
        &self,
        id: Uuid,
        state: &mut State,
        command: Command,
        snapshots: &watch::Sender<Snapshot>,
    ) -> Result<Result<(), String>> {
        if state.version() >= MOST_EVENTS {
            return Ok(Err(
                "This day has had all the changes it can take.".to_string()
            ));
        }
        let turn = self.searches.acquire().await.context("a turn to search")?;
        let mut next = state.clone();
        // A repair is a search, too slow for the threads that serve everyone.
        let changed = tokio::task::spawn_blocking(move || {
            next.apply(command)
                .map(|()| snapshot(&next).map(|message| (next, message)))
        });
        let (next, message) = match changed.await.context("changing the day")? {
            Ok(changed) => changed?,
            Err(reason) => return Ok(Err(reason)),
        };
        drop(turn);
        store::append(&self.pool, id, next.version(), command).await?;
        *state = next;
        snapshots.send_replace(message);
        Ok(Ok(()))
    }
}

fn replay(sample: Arc<Sample>, events: Vec<Command>) -> State {
    let mut state = State::new(sample);
    for command in events {
        // Accepted once, so refused only if the rules have changed since.
        if let Err(reason) = state.apply(command) {
            tracing::warn!(?command, reason, "an old event no longer applies");
            state.skip();
        }
    }
    state
}
