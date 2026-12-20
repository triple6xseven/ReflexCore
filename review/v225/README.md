# ReflexCore v225 review branch

This standalone review branch contains three candidate fixes and their audit records. It is not a release or a merge of protected `main`.

- Frozen audit base: `0f9a77323af183b7f49fe011ed78fc173322a0cd`.
- Publication parent: `b61e7d3273ed151e8b1f0dd7c70bccbb7b46bf6c`. The touched paths were unchanged since the frozen base.
- Start with the [follow-up qualification summary](follow-up/SUMMARY.md). The [original audit](original/SUMMARY.md) preserves the frozen findings and patch inputs. The three candidate commits are already applied on this branch: do not apply the archived patches again.
- Cloud checks and Git applicability passed. Native Windows tests had not run at publication time. Check the `Windows runtime` workflow for this exact branch head; the standalone absent/empty File Intelligence fixture still needs an explicit run on a disposable NTFS profile. No Windows build was started on the operator computer, no installer was prepared, and protected `main` was not changed by this handoff.
