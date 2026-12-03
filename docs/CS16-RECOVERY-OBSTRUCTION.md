# Deterministic obstruction probe

Run the existing owned Test-CS16ApproachObservations.ps1 runner with
-RecoveryObstruction -AllowOwnedFixture. This stages four A/B/B/A trials
on one frozen Dust II pose and a three-node graph. Protocol 2 uses 175
seconds for acquisition and reserves the final five seconds of the 180
second ceiling for teardown. Learning stays off.

Before movement, the owned fixture verifies absent, present and removed
with the complete production nav_walk predicate. It records a direct
hull trace independently of the fallback, including fraction, hit entity
and obstacle properties. The old stationary box is measured once as a
negative control. The staged pushable uses MOVETYPE_PUSHSTEP. The same
entity must block the direct original leg and goal and allow both
alternatives. A refusal stops the run before dispatch of the panel.
Each trial rechecks these conditions from its independently observed
pre-obstruction pose and reports a terminal reason.

A uses the normal replan. B enables suffix repair. The initial pose and
retained route are fixture inputs. The actor must travel 12 to 38 units
on the original leg before the observer places a solid box. The observer
checks runtime hull legality before and after placement. The original leg
and direct goal must be blocked and both alternatives must remain legal.
The unchanged production motor executes the selected action.

Success requires all four terminal outcomes, node 2 for A and node 1 for
B, a matching motor dispatch, at least 24 units of independently sampled
progress, and arrival within 26 horizontal and 24 vertical units within
2,200 ms. An interruption, timeout, or missing witness is retained as
such. This single-pose probe grants no training or production authority.
