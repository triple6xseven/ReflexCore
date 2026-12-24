# Two independent performance handoffs

Base 948b54412b53c85e5e79190c6c8f917cc3157e3b. No production source modified or installed. Integrator owns applying/qualifying. Both patches jointly apply to a clean archive. Core and experimental native index cargo check --offline --locked --tests --target x86_64-pc-windows-gnu both pass (10.75 s and .83 s warm). No native Windows execution.

- Core planner: single state map and contiguous adjacency chain, preserves stable order and all 110,592 generated route/error comparisons. 2,048-edge chain allocation calls 2,094→36. Descending parallel edges modest 6% slowdown; no universal speed claim.
- Experimental FIDX: validated byte slices avoid unnecessary UTF-8 reconversion on comparison, preserve original validation and materialization. At 1M generated rows, full absent query p50 21.78→5.94 ms; deep path at offset 500,000 629.89→184.70 ms. Host warm CPU only; not shipping SQLite or native NTFS timing.
