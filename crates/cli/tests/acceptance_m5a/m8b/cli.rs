//! AC-16.a: `sendrook send` refuses MQTT with a setup error. AC-16.f: SOAP sends like
//! HTTP and the runner skips only MQTT. AC-21.h: a SOAP Fault is a `soap.fault`
//! warning on stderr.

use std::thread;
use std::time::Duration;

use sendrook_model::SoapVersion;
use serde_json::Value;

use super::support::*;

/// Every warning code of every item of a JSON run report.
fn item_warnings(doc: &Value) -> Vec<(String, String)> {
    let mut out = vec![];
    for it in doc["iterations"].as_array().into_iter().flatten() {
        for item in it["items"].as_array().into_iter().flatten() {
            for w in item["warnings"].as_array().into_iter().flatten() {
                out.push((
                    w["code"].as_str().unwrap_or_default().to_string(),
                    w["args"]["kind"].as_str().unwrap_or_default().to_string(),
                ));
            }
        }
    }
    out
}

#[test]
fn ac16_a_send_mqtt_is_kind_unsupported() {
    let fx = Fixture::new();
    let missing_env = fx.send(SENSORS_FILE, "Nope", &[]);
    assert!(
        stderr(&missing_env).contains("env.not_found"),
        "{}",
        stderr(&missing_env)
    );
    let setup_code = missing_env.status.code();
    assert_ne!(setup_code, Some(0));

    let out = fx.send(SENSORS_FILE, "Local", &[]);
    assert_eq!(out.status.code(), setup_code, "{}", stderr(&out));
    assert!(
        stderr(&out).contains("send.kind_unsupported"),
        "{}",
        stderr(&out)
    );

    let out = fx.send(SENSORS_FILE, "Local", &["--format", "json"]);
    assert_eq!(out.status.code(), setup_code);
    let doc: Value = serde_json::from_str(&stdout(&out))
        .unwrap_or_else(|e| panic!("{e}: {}\nstderr: {}", stdout(&out), stderr(&out)));
    assert_eq!(doc["schema"], "sendrook.send/1");
    assert_eq!(doc["error"]["code"], "send.kind_unsupported");
    assert_eq!(doc["error"]["args"]["kind"], "mqtt");

    thread::sleep(Duration::from_millis(200));
    assert!(fx.mqtt.packets().is_empty(), "{:?}", fx.mqtt.packets());
}

#[test]
fn ac16_f_send_soap_and_run_skips_only_mqtt() {
    let fx = Fixture::new();
    let out = fx.send(CURRENCY_FILE, "Local", &["--format", "json"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let doc: Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(doc["response"]["status"], 200);

    let report = fx.tmp.path().join("report.json");
    let out = fx
        .sendrook()
        .current_dir(&fx.root)
        .arg("run")
        .arg(fx.root.join("collections/protocols"))
        .args(["--env", "Local", "--reporter-json-export"])
        .arg(&report)
        .output()
        .unwrap();
    let text = std::fs::read_to_string(&report)
        .unwrap_or_else(|e| panic!("{e}; stderr: {}", stderr(&out)));
    let doc: Value = serde_json::from_str(&text).unwrap();
    let skipped: Vec<String> = item_warnings(&doc)
        .into_iter()
        .filter(|(code, _)| code == "run.kind_skipped")
        .map(|(_, kind)| kind)
        .collect();
    assert_eq!(skipped, ["mqtt", "mqtt", "mqtt"], "{doc}");
    let posts = fx
        .soap
        .requests()
        .into_iter()
        .filter(|r| r.method == "POST")
        .count();
    assert_eq!(posts, 4, "one send + three run items");
}

#[test]
fn ac21_h_fault_on_stderr() {
    let fx = Fixture::new();
    let file = "collections/protocols/currency-converter-xxx.req.yaml";
    fx.write_request(
        file,
        &currency(
            "CurrencyConverter XXX",
            SoapVersion::Soap11,
            "XXX",
            "{{soapBase}}/currency.wsdl",
        ),
    );
    let out = fx.send(file, "Local", &[]);
    let err = stderr(&out);
    assert!(err.contains("soap.fault"), "{err}");
    assert!(err.contains("Unknown currency XXX"), "{err}");
}
