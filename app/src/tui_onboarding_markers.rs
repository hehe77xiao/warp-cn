use warpui::{Entity, ModelContext, SingletonEntity};

/// Local, monotonic TUI onboarding markers; consumption is tracked for the
/// current process only.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TuiOnboardingMarker {
    FirstZeroState,
    FirstCreditGate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TuiOnboardingMarkersState {
    Loading,
    Ready {
        first_zero_state_available: bool,
        first_credit_gate_available: bool,
    },
}

/// Events emitted as the marker snapshot becomes ready.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TuiOnboardingMarkersEvent {
    Loading,
    Ready,
}

/// Local marker model for the TUI's once-per-process surfaces.
pub struct TuiOnboardingMarkers {
    state: TuiOnboardingMarkersState,
}

impl TuiOnboardingMarkers {
    pub fn new() -> Self {
        Self {
            state: TuiOnboardingMarkersState::Ready {
                first_zero_state_available: true,
                first_credit_gate_available: true,
            },
        }
    }

    /// Invalidates the marker snapshot before a signed-out terminal can be
    /// created for the next browser authentication flow.
    pub fn reset_for_account_transition(&mut self, ctx: &mut ModelContext<Self>) {
        self.state = TuiOnboardingMarkersState::Loading;
        ctx.emit(TuiOnboardingMarkersEvent::Loading);
        ctx.notify();
    }

    pub fn is_ready(&self) -> bool {
        matches!(self.state, TuiOnboardingMarkersState::Ready { .. })
    }

    /// Consumes a marker for this snapshot. Returning `false` means the marker
    /// was loading or had already been consumed in this process.
    pub fn consume(&mut self, marker: TuiOnboardingMarker, ctx: &mut ModelContext<Self>) -> bool {
        if !self.take_available(marker) {
            return false;
        }
        ctx.notify();
        true
    }

    fn take_available(&mut self, marker: TuiOnboardingMarker) -> bool {
        let TuiOnboardingMarkersState::Ready {
            first_zero_state_available,
            first_credit_gate_available,
        } = &mut self.state
        else {
            return false;
        };
        let available = match marker {
            TuiOnboardingMarker::FirstZeroState => first_zero_state_available,
            TuiOnboardingMarker::FirstCreditGate => first_credit_gate_available,
        };
        std::mem::take(available)
    }

    #[cfg(any(test, feature = "test-util"))]
    pub fn new_ready_for_test(
        first_zero_state_available: bool,
        first_credit_gate_available: bool,
    ) -> Self {
        Self {
            state: TuiOnboardingMarkersState::Ready {
                first_zero_state_available,
                first_credit_gate_available,
            },
        }
    }

    #[cfg(any(test, feature = "test-util"))]
    pub fn set_ready_for_test(
        &mut self,
        first_zero_state_available: bool,
        first_credit_gate_available: bool,
        ctx: &mut ModelContext<Self>,
    ) {
        self.state = TuiOnboardingMarkersState::Ready {
            first_zero_state_available,
            first_credit_gate_available,
        };
        ctx.emit(TuiOnboardingMarkersEvent::Ready);
        ctx.notify();
    }
}

impl Entity for TuiOnboardingMarkers {
    type Event = TuiOnboardingMarkersEvent;
}
impl SingletonEntity for TuiOnboardingMarkers {}

#[cfg(test)]
#[path = "tui_onboarding_markers_tests.rs"]
mod tests;
