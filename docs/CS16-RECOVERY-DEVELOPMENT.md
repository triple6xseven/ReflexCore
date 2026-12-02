# Obstruction recovery development study

Protocol ID: cs16-recovery-development-v1. Scope: the owned loopback
Dust II fixture and the existing motion controller. This exploratory
study has no fit, evaluation panel, or activation operation.

## Question and design

Does a lost graph segment offer a distinct, locally reachable action
which can preserve the existing route? Arm A uses the existing native
replan. Arm B retains the remaining suffix by walking straight to the
successor of the lost segment. The probe requires the original segment
to fail a live walking check or the existing 1.35-second motion timeout.
The candidate must pass the same live walking check. The existing replan
must also produce a route. The two first legs must differ by at least
35 rounded degrees, with endpoints at least 64 units apart and both
endpoints more than 32 horizontal units away. Otherwise the ordinary
native controller proceeds. No option sees privileged enemy state.

Eight development poses come from unused seed-route rows. Each pose has
two trials, with A/B then B/A alternating by pose. Prior training and
held-out positions are excluded. The fixture starts each round and
provisions its initial pose. The actor moves using the existing native
motor. A separate observer reads engine positions every 100 ms. It never
moves the actor after the trial has opened. Combat and further replanning
can interrupt the trial. A second replan is not suppressed.

## Evidence and gate

The immutable report, start schedule, module, map, opponent, and route
hashes identify this single isolated run. The records bind one trial and
arm to the session, round, actor userid and life. A scored option is
never accepted as movement evidence. The first applied motor command
is recorded separately and has to agree with the decision pose and
identity. A readback of engine positions supplies the effect. Recovery
means entering the chosen endpoint's horizontal 26-unit and vertical
24-unit envelope. Report time to improve horizontal distance by 24
units and time to endpoint. A second plan, life loss, combat, or a
different objective can interrupt. A timed-out route needs an observed
2.2-second horizon. The remaining explicit terminal outcomes include
no obstructed segment with a suffix, no distinct reachable choice,
or unavailable placement. Missing or invalid witnesses never count
as observable recovery.

Before proposing training, require all sixteen outcomes to be explicitly
accounted for, at least four poses with two independently corroborated
action outcomes, at least one successful arrival and genuine paired
variation (different terminal effect or at least 250 ms difference
in time to endpoint). Progress and interruptions are reported with
their denominators. A passing development gate still requires a new
prospective training and test protocol and independent promotion.

Budget: one disposable server, at most 300 seconds including setup and
teardown, the existing hard resource limits and a stable startup margin.
The runner creates a new, non-reusable development reservation. Keep
the historical v1/v2 ledger, candidates and consumed panel intact.
Use the normal production controller for regular play.

## Running

~~~powershell
.	asksTest-CS16ApproachObservations.ps1 -AllowOwnedFixture -RecoveryDevelopment -Server <owned-hlds.exe> -EvidenceDirectory <new-private-directory>
reflexcore cs16 learning inspect-recovery-development <private-evidence-directory>
~~~

The offline command reads frozen diagnostics. It has no write, fit,
selection, or runtime activation authority.
