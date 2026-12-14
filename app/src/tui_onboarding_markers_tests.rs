use warpui::App;

use super::{TuiOnboardingMarker, TuiOnboardingMarkers, TuiOnboardingMarkersState};

#[test]
fn markers_are_unavailable_until_ready() {
    let mut markers = TuiOnboardingMarkers {
        state: TuiOnboardingMarkersState::Loading,
    };

    assert!(!markers.is_ready());
    assert!(!markers.take_available(TuiOnboardingMarker::FirstZeroState));
    assert!(!markers.take_available(TuiOnboardingMarker::FirstCreditGate));
}

#[test]
fn local_default_makes_both_markers_available_and_consumption_monotonic() {
    let mut markers = TuiOnboardingMarkers::new();

    assert!(markers.is_ready());
    assert!(markers.take_available(TuiOnboardingMarker::FirstZeroState));
    assert!(!markers.take_available(TuiOnboardingMarker::FirstZeroState));
    assert!(markers.take_available(TuiOnboardingMarker::FirstCreditGate));
    assert!(!markers.take_available(TuiOnboardingMarker::FirstCreditGate));
}

#[test]
fn marker_consumption_is_monotonic_and_independent() {
    let mut markers = TuiOnboardingMarkers::new_ready_for_test(true, true);

    assert!(markers.take_available(TuiOnboardingMarker::FirstZeroState));
    assert!(!markers.take_available(TuiOnboardingMarker::FirstZeroState));
    assert!(markers.take_available(TuiOnboardingMarker::FirstCreditGate));
    assert!(!markers.take_available(TuiOnboardingMarker::FirstCreditGate));
}

#[test]
fn account_transition_hides_markers_until_ready_again() {
    App::test((), |mut app| async move {
        let markers = app.add_singleton_model(|_| TuiOnboardingMarkers::new());

        markers.update(&mut app, |markers, ctx| {
            markers.reset_for_account_transition(ctx);
        });

        markers.read(&app, |markers, _| {
            assert!(!markers.is_ready());
        });

        markers.update(&mut app, |markers, _| {
            assert!(!markers.take_available(TuiOnboardingMarker::FirstZeroState));
        });

        markers.update(&mut app, |markers, ctx| {
            markers.set_ready_for_test(true, false, ctx);
        });

        markers.read(&app, |markers, _| {
            assert!(markers.is_ready());
        });

        markers.update(&mut app, |markers, _| {
            assert!(markers.take_available(TuiOnboardingMarker::FirstZeroState));
            assert!(!markers.take_available(TuiOnboardingMarker::FirstCreditGate));
        });
    });
}
