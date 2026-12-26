use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use crate::capture::{CaptureConfig, CaptureEvent, CaptureHandle, TelemetryUiState, start_capture};

struct RuntimeInner {
    handle: Option<CaptureHandle>,
    state: TelemetryUiState,
    pending_events: VecDeque<CaptureEvent>,
    stop_pending: bool,
}

struct RuntimeShared {
    inner: Mutex<RuntimeInner>,
}

impl RuntimeShared {
    fn lock(&self) -> MutexGuard<'_, RuntimeInner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Drop for RuntimeShared {
    fn drop(&mut self) {
        let handle = {
            let mut inner = self
                .inner
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            inner.stop_pending = true;
            inner.state = stopped_state();
            inner.handle.take()
        };
        if let Some(handle) = handle {
            handle.stop();
        }
    }
}

#[derive(Clone)]
pub struct CaptureRuntime {
    shared: Arc<RuntimeShared>,
}

impl Default for CaptureRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl CaptureRuntime {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(RuntimeShared {
                inner: Mutex::new(RuntimeInner {
                    handle: None,
                    state: TelemetryUiState::default(),
                    pending_events: VecDeque::new(),
                    stop_pending: false,
                }),
            }),
        }
    }

    pub fn start(&self, config: CaptureConfig) -> Result<(), String> {
        self.start_with(config, start_capture)
    }

    pub fn start_with(
        &self,
        config: CaptureConfig,
        starter: impl FnOnce(CaptureConfig) -> Result<CaptureHandle, String>,
    ) -> Result<(), String> {
        let mut inner = self.shared.lock();
        if inner.stop_pending {
            return Err("Capture is stopping".to_owned());
        }
        if inner.handle.is_some() {
            return Err("Capture is already running".to_owned());
        }
        let handle = starter(config)?;
        inner.handle = Some(handle);
        inner.state = TelemetryUiState::default();
        inner
            .pending_events
            .retain(|event| matches!(event, CaptureEvent::LapSaved { .. }));
        Ok(())
    }

    pub fn stop(&self) {
        let handle = loop {
            let mut inner = self.shared.lock();
            if inner.stop_pending {
                drop(inner);
                thread::sleep(Duration::from_millis(1));
                continue;
            }
            inner.stop_pending = true;
            inner.state = stopped_state();
            break inner.handle.take();
        };
        if let Some(handle) = handle {
            let events = handle.stop_and_collect();
            let mut inner = self.shared.lock();
            inner.state = stopped_state();
            for event in events {
                push_pending_event(&mut inner.pending_events, event);
            }
        }
        let mut inner = self.shared.lock();
        inner.state = stopped_state();
        inner.stop_pending = false;
    }

    pub fn is_running(&self) -> bool {
        self.shared.lock().handle.is_some()
    }

    pub fn snapshot(&self) -> TelemetryUiState {
        self.shared.lock().state.clone()
    }

    pub fn request_capture(&self) -> Result<(), String> {
        let inner = self.shared.lock();
        let handle = inner
            .handle
            .as_ref()
            .ok_or_else(|| "Capture is not running".to_owned())?;
        handle.request_capture()
    }

    pub fn cancel_capture(&self) -> Result<(), String> {
        let inner = self.shared.lock();
        let handle = inner
            .handle
            .as_ref()
            .ok_or_else(|| "Capture is not running".to_owned())?;
        handle.cancel_capture()
    }

    pub fn refresh_state(&self) {
        let mut inner = self.shared.lock();
        let RuntimeInner {
            handle,
            state,
            pending_events,
            ..
        } = &mut *inner;
        let Some(handle) = handle.as_ref() else {
            return;
        };
        while let Ok(event) = handle.events.try_recv() {
            match event {
                CaptureEvent::State(next) => {
                    *state = next.clone();
                    push_pending_event(pending_events, CaptureEvent::State(next));
                }
                CaptureEvent::Stopped => {
                    *state = stopped_state();
                    push_pending_event(pending_events, CaptureEvent::Stopped);
                }
                other => push_pending_event(pending_events, other),
            }
        }
    }

    pub fn poll_events(&self) -> Vec<CaptureEvent> {
        let mut inner = self.shared.lock();
        let RuntimeInner {
            handle,
            state,
            pending_events,
            ..
        } = &mut *inner;
        let mut events = VecDeque::new();
        for event in pending_events.drain(..) {
            push_pending_event(&mut events, event);
        }
        if let Some(handle) = handle.as_ref() {
            while let Ok(event) = handle.events.try_recv() {
                match &event {
                    CaptureEvent::State(next) => *state = next.clone(),
                    CaptureEvent::Stopped => *state = stopped_state(),
                    CaptureEvent::LapSaved { .. } | CaptureEvent::Error(_) => {}
                }
                push_pending_event(&mut events, event);
            }
        }
        events.into_iter().collect()
    }
}

fn push_pending_event(pending: &mut VecDeque<CaptureEvent>, event: CaptureEvent) {
    match event {
        CaptureEvent::State(_) | CaptureEvent::Stopped => {
            pending
                .retain(|queued| !matches!(queued, CaptureEvent::State(_) | CaptureEvent::Stopped));
        }
        CaptureEvent::Error(_) => {
            pending.retain(|queued| !matches!(queued, CaptureEvent::Error(_)));
        }
        CaptureEvent::LapSaved { .. } => {}
    }
    pending.push_back(event);
}

fn stopped_state() -> TelemetryUiState {
    TelemetryUiState {
        running: false,
        ..Default::default()
    }
}
