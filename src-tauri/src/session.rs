use crate::scanner::Progress;
use serde::Serialize;
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicU64, Ordering},
};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Running,
    Pausing,
    Paused,
    Cancelling,
    Saving,
    Cancelled,
    Completed,
    Failed,
}
impl Phase {
    pub fn terminal(self) -> bool {
        matches!(self, Self::Cancelled | Self::Completed | Self::Failed)
    }
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub session: String,
    pub sequence: u64,
    pub phase: Phase,
    pub progress: Option<Progress>,
    pub snapshot: Option<i64>,
    pub error: Option<String>,
}
struct State {
    update: Update,
    workers: usize,
}
impl State {
    fn transition(&mut self, phase: Phase) {
        self.update.phase = phase;
        self.update.sequence += 1;
    }
    fn acknowledge_pause(&mut self) {
        if self.workers == 0 && self.update.phase == Phase::Pausing {
            self.transition(Phase::Paused)
        }
    }
}
pub struct Control {
    state: Mutex<State>,
    wake: Condvar,
}
impl Default for Control {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let session = format!("{time}-{}", NEXT.fetch_add(1, Ordering::Relaxed));
        Self {
            state: Mutex::new(State {
                update: Update {
                    session,
                    sequence: 0,
                    phase: Phase::Running,
                    progress: None,
                    snapshot: None,
                    error: None,
                },
                workers: 0,
            }),
            wake: Condvar::new(),
        }
    }
}
impl Control {
    pub fn status(&self) -> Update {
        self.state.lock().unwrap().update.clone()
    }
    pub fn pause(&self, pause: bool) -> Result<Update, String> {
        let mut state = self.state.lock().unwrap();
        match (pause, state.update.phase) {
            (true, Phase::Running) => {
                state.transition(Phase::Pausing);
                state.acknowledge_pause()
            }
            (false, Phase::Paused | Phase::Pausing) => {
                state.transition(Phase::Running);
                self.wake.notify_all()
            }
            _ => return Err("Scan is not in a state that accepts this pause request".into()),
        }
        Ok(state.update.clone())
    }
    pub fn cancel(&self) -> Result<Update, String> {
        let mut state = self.state.lock().unwrap();
        if !matches!(
            state.update.phase,
            Phase::Running | Phase::Paused | Phase::Pausing
        ) {
            return Err("Scan can no longer be cancelled".into());
        }
        state.transition(Phase::Cancelling);
        self.wake.notify_all();
        Ok(state.update.clone())
    }
    pub fn progress(&self, progress: Progress) -> Option<Update> {
        let mut state = self.state.lock().unwrap();
        if !matches!(state.update.phase, Phase::Running | Phase::Pausing) {
            return None;
        }
        state.update.progress = Some(progress);
        state.update.sequence += 1;
        Some(state.update.clone())
    }
    pub fn complete(&self, result: Result<i64, String>) -> Update {
        let mut state = self.state.lock().unwrap();
        if state.update.phase.terminal() {
            return state.update.clone();
        }
        match result {
            _ if state.update.phase == Phase::Cancelling => state.transition(Phase::Cancelled),
            Ok(id) if state.update.phase == Phase::Saving => {
                state.update.snapshot = Some(id);
                state.transition(Phase::Completed)
            }
            other => {
                state.update.error = Some(
                    other
                        .err()
                        .unwrap_or_else(|| "Invalid scan completion".into()),
                );
                state.transition(Phase::Failed)
            }
        }
        self.wake.notify_all();
        state.update.clone()
    }
    fn wait<'a>(
        &self,
        state: std::sync::MutexGuard<'a, State>,
    ) -> Result<std::sync::MutexGuard<'a, State>, String> {
        let state = self
            .wake
            .wait_while(state, |s| {
                matches!(s.update.phase, Phase::Pausing | Phase::Paused)
            })
            .unwrap();
        if state.update.phase != Phase::Running {
            return Err("Scan cancelled".into());
        }
        Ok(state)
    }
    pub(crate) fn checkpoint(&self, finish: bool) -> Result<(), String> {
        let mut state = self.wait(self.state.lock().unwrap())?;
        if finish {
            state.transition(Phase::Saving)
        }
        Ok(())
    }
    pub(crate) fn worker(&self) -> Result<Worker<'_>, String> {
        let mut state = self.wait(self.state.lock().unwrap())?;
        state.workers += 1;
        Ok(Worker(self))
    }
}
pub(crate) struct Worker<'a>(&'a Control);
impl Worker<'_> {
    pub fn checkpoint(&self) -> Result<(), String> {
        let mut state = self.0.state.lock().unwrap();
        if state.update.phase == Phase::Running {
            return Ok(());
        }
        state.workers -= 1;
        state.acknowledge_pause();
        let mut state = self
            .0
            .wake
            .wait_while(state, |s| {
                matches!(s.update.phase, Phase::Pausing | Phase::Paused)
            })
            .unwrap();
        state.workers += 1;
        if state.update.phase != Phase::Running {
            return Err("Scan cancelled".into());
        }
        Ok(())
    }
}
impl Drop for Worker<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().unwrap();
        state.workers -= 1;
        state.acknowledge_pause();
    }
}

#[derive(Default)]
pub struct Sessions(Option<Arc<Control>>);
impl Sessions {
    pub fn active(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|s| !s.status().phase.terminal())
    }
    pub fn start(&mut self) -> Result<Arc<Control>, String> {
        if self.active() {
            return Err("A scan is already running".into());
        }
        let control = Arc::new(Control::default());
        self.0 = Some(control.clone());
        Ok(control)
    }
    pub fn current(&self) -> Option<Update> {
        self.0.as_ref().map(|s| s.status())
    }
    pub fn get(&self, id: &str) -> Result<&Control, String> {
        self.0
            .as_deref()
            .filter(|s| s.status().session == id)
            .ok_or_else(|| "Unknown or stale scan session".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pause_only_acknowledges_when_all_readers_have_stopped() {
        let c = Control::default();
        let first = c.worker().unwrap();
        let second = c.worker().unwrap();
        assert_eq!(c.pause(true).unwrap().phase, Phase::Pausing);
        drop(first);
        assert_eq!(c.status().phase, Phase::Pausing);
        drop(second);
        assert_eq!(c.status().phase, Phase::Paused);
        assert_eq!(c.pause(false).unwrap().phase, Phase::Running);
        assert_eq!(c.cancel().unwrap().phase, Phase::Cancelling);
        assert!(c.worker().is_err());
    }
}
