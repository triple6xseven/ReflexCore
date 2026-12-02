# Deterministic obstruction probe

Run the existing owned Test-CS16ApproachObservations.ps1 runner with
-RecoveryObstruction -AllowOwnedFixture. This stages four A/B/B/A trials
on one frozen Dust II pose and a three-node graph. The 180-second ceiling
includes startup and the trials. The runner records cleanup as charged
time. Learning stays off.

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
