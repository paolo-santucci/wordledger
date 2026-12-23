//! The shared headless layout harness (spec 5.1.6, FR-46 to FR-53): every route
//! at 900x640 and 1440x900, a geometry audit and a bounds dump, and the gate
//! over them (TASK-38): the matrix of every scene, the width bands, the bounds
//! files and the completeness of the routes. Feature tasks assert their own
//! routes through [`harness::run_scene`] from their own test files.

mod audit;
#[cfg(test)]
mod audit_tests;
#[cfg(test)]
mod bands_tests;
mod bounds;
#[cfg(test)]
mod bounds_tests;
pub(crate) mod harness;
#[cfg(test)]
mod harness_tests;
#[cfg(test)]
mod matrix_tests;
#[cfg(test)]
mod routes_tests;
mod scenes;

// Part of the interface of the harness, for the tests of the features.
#[allow(unused_imports)]
pub(crate) use audit::Violation;
#[allow(unused_imports)]
pub(crate) use harness::{Size, run_scene};
