//! Runner acceptance clauses of `sendrook-script`: the iteration and data row a job carries
//! reach `pm.info` and `pm.iterationData`.
//!
//! Run: `cargo test -p sendrook-script --features acceptance --test acceptance_m5a m5b::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-06.g | `iteration::ac06_g_job_iteration_and_data_reach_pm` |

mod iteration;
