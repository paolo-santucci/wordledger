//! The test doubles of the M5 ports, checked on their own. Other test targets
//! include `doubles.rs` by path.

mod doubles;

use std::thread;
use std::time::Duration;

use doubles::{FailingValidator, NoValidator, PassingValidator, ScriptedRenderer, Step, job};
use wl_application::documents::{
    RenderFailure, RenderOutcome, RenderPort, ValidationOutcome, ValidatorPort,
};
use wl_backend_api::{BackendError, CancelToken, UnavailableValidator};

#[test]
fn fr_tpl_02_scripted_renderer() {
    let renderer = ScriptedRenderer::new([
        Step::Pages(2),
        Step::Failure(RenderFailure::Compile),
        Step::Delay(Duration::from_millis(10)),
        Step::Delay(Duration::from_secs(30)),
    ]);
    let cancel = CancelToken::default();
    let outcome = || {
        renderer
            .render(&job(), &cancel)
            .map(|output| output.outcome)
    };

    assert!(matches!(
        outcome(),
        Ok(RenderOutcome::Raster { page_count: 2, pages }) if pages.len() == 2
    ));
    assert!(matches!(
        outcome(),
        Ok(RenderOutcome::Failed {
            failure: RenderFailure::Compile,
            ..
        })
    ));
    assert!(matches!(
        outcome(),
        Ok(RenderOutcome::Raster { page_count: 1, .. })
    ));

    let canceller = thread::spawn({
        let cancel = cancel.clone();
        move || {
            thread::sleep(Duration::from_millis(20));
            cancel.cancel();
        }
    });
    assert_eq!(outcome(), Err(BackendError::Cancelled));
    canceller.join().unwrap();
    assert_eq!(renderer.jobs().len(), 4);
}

#[test]
fn fr_tpl_11_validator_doubles() {
    let cancel = CancelToken::default();
    let validate = |validator: &dyn ValidatorPort| validator.validate(b"%PDF-", &cancel);

    assert!(matches!(
        validate(&PassingValidator),
        ValidationOutcome::Passed(_)
    ));
    assert!(matches!(
        validate(&FailingValidator),
        ValidationOutcome::Failed(_)
    ));
    assert_eq!(
        validate(&NoValidator),
        ValidationOutcome::Unavailable(UnavailableValidator::NotConfigured)
    );
}
