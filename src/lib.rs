//! Pure observation code shared by the Windows runtime, capture helper and tests.
//! No process, input or permission ownership crosses this boundary.
#[path = "vision/rvf1.rs"]
pub mod rvf1;
#[path = "../games/strategy/lib.rs"]
pub mod strategy;
pub use strategy::replanning;

impl strategy::Evidence {
    /// Oracle borrows the measured strip without accessing candidate positions.
    pub fn measured_bar(&self) -> Option<&strategy::ruler::Ruler> {
        self.bar.as_ref()
    }
}
