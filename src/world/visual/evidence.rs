//! Corroboration for the selected observation only. The caller must complete
//! owned readback before publishing a historical record.
use super::super::{SourceProfile, ValueFinding};
use super::{
    task_integrity, Fact, Gate, Geometry, Packet, Presence, Result, StatusMark, Stream,
    MAX_AGE_100NS,
};
use serde::Serialize;

/// Independent readbacks are meaningful only for their own predicate.
/// A logical status witness cannot establish what WPF actually painted.
#[derive(Clone, Copy, Serialize)]
#[serde(tag = "witness", content = "value", rename_all = "snake_case")]
pub(super) enum Readback {
    ClientGeometry(Geometry),
    NativeStatus(StatusMark),
    RenderedMarker(StatusMark),
}

impl Readback {
    pub(super) fn agrees(self, frame: Packet) -> bool {
        match self {
            Self::ClientGeometry(size) => frame.size == size,
            Self::NativeStatus(mark) | Self::RenderedMarker(mark) => frame.marker == Some(mark),
        }
    }
}

impl Gate {
    // Bind only after the external witness completes, before closing the source.
    // The returned record is historical. Consumers must never treat it as a lease.
    pub(super) fn report(
        &self,
        world: &Stream,
        frame: Packet,
        independent: Readback,
        verified_at: i64,
    ) -> Result<serde_json::Value> {
        task_integrity::check_cancel()?;
        let current = self
            .current_at_readback(&world.entity, frame, verified_at)
            .ok_or("Visual evidence expired or changed during independent verification")?;
        let native = world
            .last
            .as_ref()
            .filter(|item| {
                self.session.as_ref() == Some(&world.id)
                    && item.session == world.id
                    && item.entity == world.entity
                    && item.capture_start >= current.accepted_at
                    && item.facts.owned_process == Fact::known(Presence::Present)
                    && item.facts.owned_window == Fact::known(Presence::Present)
            })
            .ok_or("Missing matching native observation")?;
        if !independent.agrees(frame) {
            return Err("The independent witness does not corroborate this frame".into());
        }
        // Only the exact native Ready assertion is qualified by this fixture.
        // Different is not proof of Waiting; rendered-marker evidence remains
        // independent and may intentionally disagree with logical status.
        if let Readback::NativeStatus(mark) = independent {
            if world.profile != SourceProfile::Wpf
                || mark != StatusMark::Ready
                || native.facts.output_element != Fact::known(Presence::Present)
                || native.facts.output_value != Fact::known(ValueFinding::Expected)
            {
                return Err(
                    "The native observation does not corroborate the logical status".into(),
                );
            }
        }
        let deadline = frame
            .captured
            .checked_add(MAX_AGE_100NS)
            .ok_or("Frame deadline is not representable")?;
        Ok(serde_json::json!({
            "schema": "reflexcore.world.frame_evidence.v1",
            "source": "owned_fixture_client",
            "owner": world.entity,
            "session": world.id,
            "world_sequence": native.sequence,
            "provider": "windows_graphics_capture",
            "protocol": "RVF1",
            "generation": frame.generation, "frame_sequence": frame.sequence,
            "size": frame.size, "stride_bytes": frame.size.width * 4,
            "pixel_format": "bgra8", "coordinates": "captured_client_pixels",
            "transform": "identity", "preprocessing": "rvf1_packed_bgra8_v1",
            "clock": "qpc_100ns",
            "capture": frame.captured, "header_received": frame.received,
            "observed": current.observed, "verified": verified_at,
            "fresh_until": deadline,
            "readback": independent,
            "quality": "corroborated_at_readback",
            "model": null,
            "execution_authority": false
        }))
    }
}
