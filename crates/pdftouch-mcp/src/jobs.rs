//! The job queue (`docs/MCP.md`, section 4): `render_pages`, a long `export_pages` and a long
//! `batch` answer `{job}` at once and go on a step at a time.
//!
//! **One thread.** A document holds PDFium handles and `Rc`-shared state, which are not `Send`;
//! so jobs do not run on a thread of their own. They run on the server's thread, one step (one
//! page, one batch step) at a time: [`crate::pump`] does a step between two input lines (the
//! stdio loop reads stdin on a second thread that only passes strings), and `wait` does steps
//! until its job ends. A step is short, so `status` is always answered at once.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::args::{
    BatchCall, DEFAULT_WAIT_MS, ExportArgs, JobArgs, MAX_WAIT_MS, RenderPagesArgs, ToolCall,
    WaitArgs,
};
use crate::out::{JobDetail, JobRow, JobStarted};
use crate::session::BatchRun;
use crate::{ErrorCode, Server, ServerStatus, Tool, ToolError, ToolOutput, WaitingFor};

/// At most this many jobs are kept; the oldest ended one makes room for a new one.
pub const MAX_JOBS: usize = 32;
/// An ended job is kept this long (10 minutes), then it is `job_expired`.
pub const JOB_KEEP_MS: u64 = 10 * 60 * 1000;
/// `export_pages` of more pages than this is a job.
pub const ASYNC_EXPORT_PAGES: usize = 20;
/// `batch` of more steps than this is a job.
pub const ASYNC_BATCH_STEPS: usize = 50;
/// `render_pages` draws at most this many pages.
pub const MAX_RENDER_PAGES: usize = 1000;

/// A clock the caller moves by hand, for tests of job expiry.
#[derive(Debug, Clone, Default)]
pub struct ManualClock(Arc<AtomicU64>);

impl ManualClock {
    /// A clock at 0 ms.
    pub fn new() -> Self {
        Self::default()
    }

    /// Moves the clock on.
    pub fn advance(&self, ms: u64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }

    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// Where the server's time comes from.
#[derive(Debug, Clone)]
enum Clock {
    System(Instant),
    Manual(ManualClock),
}

impl Clock {
    fn now_ms(&self) -> u64 {
        match self {
            Self::System(start) => u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
            Self::Manual(clock) => clock.now_ms(),
        }
    }
}

/// Where a job is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum JobState {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
}

impl JobState {
    /// Whether the job has ended (and nothing more happens to it).
    pub fn ended(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Cancelled)
    }
}

/// What is left of a job's work.
enum Work {
    Render {
        doc: u64,
        pages: Vec<usize>,
        look: crate::session::Look,
        pictures: Vec<(Vec<u8>, Value)>,
    },
    Export(ExportArgs),
    Batch(Box<BatchRun>),
    /// A write that waits for the user's answer in the window (live mode); `answer` is `None`
    /// until the user answers.
    Approval {
        call: Box<ToolCall>,
        question: String,
        answer: Option<bool>,
    },
}

impl Work {
    /// Whether the work waits for the user.
    fn waits_for_user(&self) -> bool {
        matches!(self, Work::Approval { answer: None, .. })
    }
}

/// What an ended job gives.
enum Outcome {
    Data(Value),
    Pictures(Vec<(Vec<u8>, Value)>),
    Nothing,
    Error(ToolError),
}

struct Job {
    id: u64,
    tool: Tool,
    doc: u64,
    state: JobState,
    work: Option<Work>,
    step: usize,
    steps: usize,
    started_ms: Option<u64>,
    ended_ms: Option<u64>,
    outcome: Option<Outcome>,
}

impl Job {
    fn waits_for_user(&self) -> bool {
        !self.state.ended() && self.work.as_ref().is_some_and(Work::waits_for_user)
    }

    fn progress(&self) -> f64 {
        if self.state == JobState::Done {
            1.0
        } else if self.steps == 0 {
            0.0
        } else {
            (self.step as f64 / self.steps as f64).clamp(0.0, 1.0)
        }
    }
}

/// A `wait` parked by the stdio loop, answered by [`crate::pump`].
struct Waiter {
    id: Value,
    job: u64,
    deadline_ms: u64,
}

/// The jobs of a server, and the parked `wait`s.
pub(crate) struct Jobs {
    list: Vec<Job>,
    next: u64,
    clock: Clock,
    waiters: Vec<Waiter>,
}

impl Default for Jobs {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            next: 1,
            clock: Clock::System(Instant::now()),
            waiters: Vec::new(),
        }
    }
}

fn internal(message: impl Into<String>) -> ToolError {
    ToolError::new(ErrorCode::Internal, message, "report with feedback")
}

fn to_data<T: Serialize>(value: &T) -> Result<Value, ToolError> {
    serde_json::to_value(value).map_err(|error| internal(error.to_string()))
}

impl Jobs {
    pub(crate) fn set_clock(&mut self, clock: ManualClock) {
        self.clock = Clock::Manual(clock);
    }

    fn now(&self) -> u64 {
        self.clock.now_ms()
    }

    /// Forgets the jobs that ended more than [`JOB_KEEP_MS`] ago.
    pub(crate) fn prune(&mut self) {
        let now = self.now();
        self.list.retain(|job| {
            job.ended_ms
                .is_none_or(|ended| now < ended.saturating_add(JOB_KEEP_MS))
        });
    }

    /// `busy` when a job that has not ended works on this document.
    pub(crate) fn check_free(&self, doc: u64) -> Result<(), ToolError> {
        match self
            .list
            .iter()
            .find(|job| job.doc == doc && !job.state.ended())
        {
            Some(job) => Err(ToolError::new(
                ErrorCode::Busy,
                format!(
                    "job {} ({}) works on document {doc}",
                    job.id,
                    job.tool.name()
                ),
                format!(
                    "wait(job={}) or cancel(job={}), then call again",
                    job.id, job.id
                ),
            )
            .retryable()),
            None => Ok(()),
        }
    }

    /// Whether a job is waiting or running, or a `wait` is parked.
    pub(crate) fn has_work(&self) -> bool {
        !self.waiters.is_empty() || self.list.iter().any(|job| !job.state.ended())
    }

    fn start(
        &mut self,
        tool: Tool,
        doc: u64,
        work: Work,
        steps: usize,
    ) -> Result<ToolOutput, ToolError> {
        self.prune();
        if self.list.len() >= MAX_JOBS {
            match self.list.iter().position(|job| job.state.ended()) {
                Some(oldest) => {
                    self.list.remove(oldest);
                }
                None => {
                    return Err(ToolError::new(
                        ErrorCode::LimitExceeded,
                        format!("{MAX_JOBS} jobs are already waiting or running"),
                        "wait for one to end, or cancel one",
                    )
                    .retryable());
                }
            }
        }
        let id = self.next;
        self.next = self.next.saturating_add(1);
        self.list.push(Job {
            id,
            tool,
            doc,
            state: JobState::Queued,
            work: Some(work),
            step: 0,
            steps,
            started_ms: None,
            ended_ms: None,
            outcome: None,
        });
        to_data(&JobStarted { job: id }).map(ToolOutput::Data)
    }

    fn find(&self, id: u64) -> Result<&Job, ToolError> {
        match self.list.iter().find(|job| job.id == id) {
            Some(job) => Ok(job),
            None if id >= 1 && id < self.next => Err(ToolError::new(
                ErrorCode::JobExpired,
                format!("job {id} ended long ago and was forgotten"),
                "results are kept 10 minutes or 32 jobs; start it again",
            )),
            None => Err(ToolError::new(
                ErrorCode::NotFound,
                format!("no job {id}"),
                "call status() to list jobs",
            )),
        }
    }

    /// `status(job)`: the job, and its result once it is done.
    pub(crate) fn status_of(&self, id: u64) -> Result<ToolOutput, ToolError> {
        let job = self.find(id)?;
        let eta_ms = match (job.state, job.started_ms) {
            (JobState::Running, Some(started)) if job.step > 0 => {
                let spent = self.now().saturating_sub(started);
                let left = job.steps.saturating_sub(job.step) as u64;
                Some(spent / job.step as u64 * left)
            }
            _ => None,
        };
        let mut detail = JobDetail {
            job: job.id,
            tool: job.tool,
            state: job.state,
            progress: job.progress(),
            step: job.step,
            steps: job.steps,
            eta_ms,
            error: None,
            result: None,
        };
        match &job.outcome {
            Some(Outcome::Error(error)) => detail.error = Some(error.clone()),
            Some(Outcome::Data(value)) => detail.result = Some(value.clone()),
            Some(Outcome::Pictures(pictures)) => {
                return Ok(ToolOutput::Pictures {
                    data: to_data(&detail)?,
                    pictures: pictures.clone(),
                });
            }
            Some(Outcome::Nothing) | None => {}
        }
        to_data(&detail).map(ToolOutput::Data)
    }

    /// `status()`.
    pub(crate) fn server_status(&self) -> Result<ToolOutput, ToolError> {
        let busy = self.list.iter().any(|job| !job.state.ended());
        let status = ServerStatus {
            busy,
            jobs: self
                .list
                .iter()
                .map(|job| JobRow {
                    job: job.id,
                    tool: job.tool,
                    state: job.state,
                    progress: job.progress(),
                })
                .collect(),
            waiting_for: if self.list.iter().any(Job::waits_for_user) {
                WaitingFor::User
            } else if busy {
                WaitingFor::Job
            } else {
                WaitingFor::Nothing
            },
        };
        to_data(&status).map(ToolOutput::Data)
    }

    /// Parks a `wait` of the stdio loop. `Ok(false)`: the job has ended, answer at once.
    pub(crate) fn park(&mut self, id: Value, args: &WaitArgs) -> Result<bool, ToolError> {
        let timeout = wait_timeout(args)?;
        if self.find(args.job)?.state.ended() {
            return Ok(false);
        }
        let deadline_ms = self.now().saturating_add(timeout);
        self.waiters.push(Waiter {
            id,
            job: args.job,
            deadline_ms,
        });
        Ok(true)
    }

    /// The parked `wait`s whose job has ended or whose time is up: (request id, job).
    pub(crate) fn due_waiters(&mut self) -> Vec<(Value, u64)> {
        let now = self.now();
        let mut due = Vec::new();
        let mut kept = Vec::new();
        for waiter in std::mem::take(&mut self.waiters) {
            let ended = self
                .list
                .iter()
                .find(|job| job.id == waiter.job)
                .is_none_or(|job| job.state.ended());
            if ended || now >= waiter.deadline_ms {
                due.push((waiter.id, waiter.job));
            } else {
                kept.push(waiter);
            }
        }
        self.waiters = kept;
        due
    }

    fn end(job: &mut Job, state: JobState, outcome: Outcome, now: u64) {
        job.state = state;
        job.outcome = Some(outcome);
        job.ended_ms = Some(now);
        job.work = None;
    }
}

fn wait_timeout(args: &WaitArgs) -> Result<u64, ToolError> {
    let timeout = args.timeout_ms.unwrap_or(DEFAULT_WAIT_MS);
    if timeout > MAX_WAIT_MS {
        return Err(ToolError::new(
            ErrorCode::InvalidArgument,
            format!("timeout_ms is at most {MAX_WAIT_MS}"),
            "wait again after the first wait ends",
        ));
    }
    Ok(timeout)
}

impl Server {
    /// Whether the stdio loop should keep calling [`crate::pump`] without waiting for input.
    pub fn has_work(&self) -> bool {
        self.jobs.has_work()
    }

    /// Does one step of the oldest job that has not ended. Returns whether there was one.
    pub fn tick(&mut self) -> bool {
        self.jobs.prune();
        let clock = self.jobs.clock.clone();
        let now = clock.now_ms();
        let Some(job) = self
            .jobs
            .list
            .iter_mut()
            .find(|job| !job.state.ended() && !job.waits_for_user())
        else {
            return false;
        };
        if job.state == JobState::Queued {
            job.state = JobState::Running;
            job.started_ms = Some(now);
        }
        let Some(mut work) = job.work.take() else {
            let error = internal("the job lost its work");
            self.feedback.record_internal(job.tool, &error);
            Jobs::end(job, JobState::Failed, Outcome::Error(error), now);
            return true;
        };
        let session = &mut self.session;
        let step = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            #[cfg(test)]
            crate::feedback::maybe_panic();
            step_work(session, &mut work)
        }));
        let now = clock.now_ms();
        match step {
            Ok(Ok(Some(outcome))) => Jobs::end(job, JobState::Done, outcome, now),
            Ok(Ok(None)) => {
                job.step = job.step.saturating_add(1);
                job.work = Some(work);
                return true;
            }
            Ok(Err(error)) => Jobs::end(job, JobState::Failed, Outcome::Error(error), now),
            Err(_) => {
                if let Work::Batch(run) = &mut work {
                    self.session.abandon_batch(run);
                }
                Jobs::end(
                    job,
                    JobState::Failed,
                    Outcome::Error(internal("the job failed unexpectedly")),
                    now,
                );
            }
        }
        // an internal failure is our fault: it is recorded without anyone asking
        if let Some(Outcome::Error(error)) = &job.outcome
            && error.code == ErrorCode::Internal
        {
            self.feedback.record_internal(job.tool, error);
        }
        job.step = if job.state == JobState::Done {
            job.steps
        } else {
            job.step
        };
        true
    }

    /// `wait(job, timeout_ms)`: steps until the job ends or the time is up.
    pub(crate) fn wait(&mut self, args: WaitArgs) -> Result<ToolOutput, ToolError> {
        let timeout = wait_timeout(&args)?;
        let deadline = self.jobs.now().saturating_add(timeout);
        loop {
            let job = self.jobs.find(args.job)?;
            if job.state.ended() || self.jobs.now() >= deadline || !self.tick() {
                break;
            }
        }
        self.jobs.status_of(args.job)
    }

    /// `cancel(job)`: quiet, also for a job that ended or was forgotten.
    pub(crate) fn cancel(&mut self, args: JobArgs) -> Result<ToolOutput, ToolError> {
        let now = self.jobs.now();
        let job = match self.jobs.find(args.job) {
            Ok(_) => self.jobs.list.iter_mut().find(|job| job.id == args.job),
            Err(error) if error.code == ErrorCode::JobExpired => return Ok(ToolOutput::Empty),
            Err(error) => return Err(error),
        };
        if let Some(job) = job
            && !job.state.ended()
        {
            if let Some(Work::Batch(run)) = &mut job.work {
                self.session.abandon_batch(run);
            }
            Jobs::end(
                job,
                JobState::Cancelled,
                Outcome::Error(ToolError::new(
                    ErrorCode::Cancelled,
                    format!("job {} was cancelled", args.job),
                    "start it again if it is still wanted",
                )),
                now,
            );
        }
        Ok(ToolOutput::Empty)
    }

    /// `render_pages`: always a job.
    pub(crate) fn render_pages(&mut self, args: RenderPagesArgs) -> Result<ToolOutput, ToolError> {
        if args.pages.len() > MAX_RENDER_PAGES {
            return Err(ToolError::new(
                ErrorCode::LimitExceeded,
                format!("at most {MAX_RENDER_PAGES} pages at once"),
                "ask for fewer pages",
            ));
        }
        let look = crate::session::Look::check(
            args.scale,
            args.dpi,
            args.max_px,
            args.format,
            args.quality,
            crate::session::DEFAULT_PAGE_SCALE,
        )?;
        let (pages, look) = self
            .session
            .check_render_pages(args.doc, &args.pages, look)?;
        let steps = pages.len();
        self.jobs.start(
            Tool::RenderPages,
            args.doc,
            Work::Render {
                doc: args.doc,
                pages,
                look,
                pictures: Vec::new(),
            },
            steps,
        )
    }

    /// `export_pages`: a job above [`ASYNC_EXPORT_PAGES`] pages, else at once.
    pub(crate) fn export_pages(&mut self, args: ExportArgs) -> Result<ToolOutput, ToolError> {
        let (_, pages) = self.session.check_export(&args)?;
        if pages.len() <= ASYNC_EXPORT_PAGES {
            return self.session.export_pages(args);
        }
        let doc = args.doc;
        self.jobs
            .start(Tool::ExportPages, doc, Work::Export(args), 1)
    }

    /// Live mode: a write becomes a job that waits for the user's answer in the window. The
    /// checks (document, path, overwrite) are made now, so a wrong call fails at once.
    pub(crate) fn ask_user(&mut self, call: ToolCall) -> Result<ToolOutput, ToolError> {
        let (tool, doc) = match &call {
            ToolCall::Save(args) => (Tool::Save, args.doc),
            ToolCall::SaveAs(args) => (Tool::SaveAs, args.doc),
            ToolCall::ExportPages(args) => (Tool::ExportPages, args.doc),
            _ => {
                return Err(internal("only writes are asked about"));
            }
        };
        let question = self.session.question(&call)?;
        self.jobs.start(
            tool,
            doc,
            Work::Approval {
                call: Box::new(call),
                question,
                answer: None,
            },
            1,
        )
    }

    /// The oldest write that waits for the user's answer (live mode).
    pub fn approval(&self) -> Option<crate::Approval> {
        self.jobs.list.iter().find_map(|job| match &job.work {
            Some(Work::Approval {
                question,
                answer: None,
                ..
            }) if !job.state.ended() => Some(crate::Approval {
                job: job.id,
                question: question.clone(),
            }),
            _ => None,
        })
    }

    /// The user answered the question of a job: allowed, the write runs on the next
    /// [`crate::pump`]; denied, the job fails with `denied_by_user`.
    pub fn answer(&mut self, job: u64, allow: bool) {
        let now = self.jobs.now();
        let Some(job) = self.jobs.list.iter_mut().find(|item| item.id == job) else {
            return;
        };
        if job.state.ended() {
            return;
        }
        if allow {
            if let Some(Work::Approval { answer, .. }) = &mut job.work {
                *answer = Some(true);
            }
        } else {
            let error = ToolError::new(
                ErrorCode::DeniedByUser,
                "the user said no",
                "ask the user in words before trying again",
            );
            Jobs::end(job, JobState::Failed, Outcome::Error(error), now);
        }
    }

    /// `batch`: a job above [`ASYNC_BATCH_STEPS`] steps, else at once.
    pub(crate) fn batch(&mut self, call: BatchCall) -> Result<ToolOutput, ToolError> {
        let steps = call.steps.len();
        let mut run = self.session.begin_batch(call)?;
        if steps > ASYNC_BATCH_STEPS {
            let doc = run.doc();
            // without room for the job nothing was done: the run is simply dropped
            return self
                .jobs
                .start(Tool::Batch, doc, Work::Batch(Box::new(run)), steps);
        }
        while !self.session.batch_step(&mut run)? {}
        self.session.finish_batch(&mut run)
    }
}

/// One step of a job's work: `Ok(None)` when there is more to do.
fn step_work(session: &mut crate::Session, work: &mut Work) -> Result<Option<Outcome>, ToolError> {
    match work {
        Work::Render {
            doc,
            pages,
            look,
            pictures,
        } => {
            let Some(page) = pages.get(pictures.len()).copied() else {
                return Ok(Some(Outcome::Pictures(std::mem::take(pictures))));
            };
            pictures.push(session.render_one(*doc, page, look)?);
            if pictures.len() >= pages.len() {
                return Ok(Some(Outcome::Pictures(std::mem::take(pictures))));
            }
            Ok(None)
        }
        Work::Export(args) => {
            session.export_pages(args.clone())?;
            Ok(Some(Outcome::Nothing))
        }
        Work::Approval { call, answer, .. } => {
            if *answer != Some(true) {
                return Err(ToolError::new(
                    ErrorCode::DeniedByUser,
                    "the user said no",
                    "ask the user in words before trying again",
                ));
            }
            match call.as_ref().clone() {
                ToolCall::Save(args) => session.save(args)?,
                ToolCall::SaveAs(args) => session.save_as(args)?,
                ToolCall::ExportPages(args) => session.export_pages(args)?,
                _ => return Err(internal("only writes are asked about")),
            };
            Ok(Some(Outcome::Nothing))
        }
        Work::Batch(run) => {
            if !session.batch_step(run)? {
                return Ok(None);
            }
            match session.finish_batch(run)? {
                ToolOutput::Data(value) => Ok(Some(Outcome::Data(value))),
                _ => Ok(Some(Outcome::Nothing)),
            }
        }
    }
}
