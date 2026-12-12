//! `pm.info.iteration`, `pm.info.iterationCount` and `pm.iterationData` (AC-06.g).

use crate::support::*;

#[test]
fn ac06_g_job_iteration_and_data_reach_pm() {
    let mut job = pre_job(&[concat!(
        "console.log(JSON.stringify([pm.info.iteration === 3, pm.info.iterationCount === 4, ",
        "pm.iterationData.get(\"a\") === \"1\", pm.iterationData.has(\"b\") === false]));",
    )]);
    job.info.iteration = 3;
    job.info.iteration_count = 4;
    job.vars.data = vars(&[("a", "1")]);
    let o = run(&job);
    clean(&o);
    assert_eq!(logs(&o), ["[true,true,true,true]"]);
}
