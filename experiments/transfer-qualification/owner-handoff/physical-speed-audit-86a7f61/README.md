# Two owner patches — actual shipping runtime paths

Base 86a7f616e5687d5d364f6625624a842770183b58. Both source-derived patches apply together and full Windows x64 GNU target cargo check --offline --locked --tests passes (13.73s warm). No native Windows execution, merge, or install. Integrator owns applying and qualifying.

- Immutable implementation identity (src/skill_registry/experience.rs): cache only embedded source hash once per process; eight warm calls 952→8 allocations, 1.403ms→0.15µs, initial call unchanged; no cache of live environment, executable fingerprint, consent or effect validation.
- Shipping SQLite File Intelligence (src/file_intelligence.rs): exact bounded matching parent count enables narrow path query without scanning entire scope; 995,999 generated rows, sparse path sort whole response 421.81→1.445ms p50, absent 155.04→0.745ms. Broad first-page .255→.611ms, narrow SQLite allocator peak +~200kB; not universal speedup. 481 paired fixtures, 12 cancellation/deadline cases and 2 WAL isolation checks preserve output contract. No index migration.
