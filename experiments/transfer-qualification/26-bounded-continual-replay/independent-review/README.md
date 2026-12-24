# Independent review

Decode the study25 and study26 compact artifacts with the Study24 evidence codec. Supply those directories as --old and --run and the current study directory as --source. Rebuild local-only base weights with Study22 reconstruction; pass their path as --weights.

```sh
python audit_run.py --studies "$STUDIES" --old /local/decoded25 --run /local/decoded26 --weights /local/rebuilt.json --source "$STUDIES/26-bounded-continual-replay"
python orbits.py --studies "$STUDIES" --source "$STUDIES/26-bounded-continual-replay"
python test_controls.py --studies "$STUDIES" --run /local/decoded26
```

All 17 controls pass, all 4,352 physical receipt/event/post-state records and 2,048 selected decisions reproduced independently; all four model digests and update schedules agree. The reset and warm mixed replay choose identically on all 256 new and retention cases. Two independent full executions of the runner produced byte-identical JSON, and compact round trip preserved all bytes.
