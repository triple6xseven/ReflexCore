# Owner handoffs from study26

Base d3d55df1daa354382b0588237f1b29afb360080b; fresh main 948b54412b53c85e5e79190c6c8f917cc3157e3b (#333) changes neither touched Rust module nor Studio handler. Both patches apply independently and together. Work is isolated; no change to the production branch, Windows installation, other workers' branches, Studio build or merge. The integrator owns applying/qualifying them.

- `window-diff/`: borrow immutable JSON and HWND indexes; measured 791→23 allocation calls across 32 unchanged synthetic windows, exact serialized reports on 6561 pairs, 9 tests and malformed controls.
- `undated-ranking/`: distinguish unknown day membership from confirmed absence or winner. 1111→1885 of 1885 synthetic SQLite fixtures, two cancellation/rollback controls; matched C# handler compile. Actual native Windows UI/observer still required.

Combined patched Rust Windows-target check (--offline --locked --tests --target x86_64-pc-windows-gnu) passes on base and refreshed main. No native Windows execution.
